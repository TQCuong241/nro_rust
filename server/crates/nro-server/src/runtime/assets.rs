use nro_network::SessionContext;
use nro_protocol::Message;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(crate) const RESOURCE_DOWNLOAD_WINDOW: Duration = Duration::from_mins(1);
pub(crate) const RESOURCE_DOWNLOADS_PER_IP: usize = 8;
pub(crate) const MAX_CONCURRENT_RESOURCE_DOWNLOADS: usize = 4;
pub(crate) const ASSET_REQUEST_WINDOW: Duration = Duration::from_mins(1);
pub(crate) const ASSET_REQUESTS_PER_IP: usize = 4_096;
pub(crate) const ASSET_CACHE_MAX_BYTES: usize = 64 * 1024 * 1024;
pub(crate) const ASSET_CACHE_MAX_ENTRIES: usize = 4_096;
pub(crate) const MAX_TRACKED_RATE_LIMIT_IPS: usize = 4_096;
pub(crate) const IP_LIMITER_SWEEP_INTERVAL: Duration = Duration::from_secs(1);
#[allow(dead_code)]
pub(crate) const MAX_CLIENT_MOVE_DISTANCE: i32 = 500;
pub(crate) const SESSION_REQUEST_GATE_SHARDS: usize = 64;

#[derive(Debug, Default)]
pub(crate) struct IpWindowLimiter {
    pub(crate) attempts: HashMap<IpAddr, VecDeque<Instant>>,
    last_sweep: Option<Instant>,
}

impl IpWindowLimiter {
    pub(crate) fn is_blocked(
        &mut self,
        ip: IpAddr,
        now: Instant,
        limit: usize,
        window: Duration,
    ) -> bool {
        self.prune_ip(ip, now, window);
        self.attempts
            .get(&ip)
            .is_some_and(|attempts| attempts.len() >= limit)
    }

    pub(crate) fn record(&mut self, ip: IpAddr, now: Instant, window: Duration) {
        self.prune_ip(ip, now, window);
        if !self.attempts.contains_key(&ip) && self.attempts.len() >= MAX_TRACKED_RATE_LIMIT_IPS {
            self.sweep_if_due(now, window);
            if self.attempts.len() >= MAX_TRACKED_RATE_LIMIT_IPS {
                return;
            }
        }
        let attempts = self.attempts.entry(ip).or_default();
        attempts.push_back(now);
    }

    pub(crate) fn allow(
        &mut self,
        ip: IpAddr,
        now: Instant,
        limit: usize,
        window: Duration,
    ) -> bool {
        self.prune_ip(ip, now, window);
        if !self.attempts.contains_key(&ip) && self.attempts.len() >= MAX_TRACKED_RATE_LIMIT_IPS {
            self.sweep_if_due(now, window);
            if self.attempts.len() >= MAX_TRACKED_RATE_LIMIT_IPS {
                return false;
            }
        }
        let attempts = self.attempts.entry(ip).or_default();
        if attempts.len() >= limit {
            return false;
        }
        attempts.push_back(now);
        true
    }

    pub(crate) fn prune_ip(&mut self, ip: IpAddr, now: Instant, window: Duration) {
        let mut remove = false;
        if let Some(attempts) = self.attempts.get_mut(&ip) {
            while attempts
                .front()
                .is_some_and(|attempt| now.saturating_duration_since(*attempt) >= window)
            {
                attempts.pop_front();
            }
            remove = attempts.is_empty();
        }
        if remove {
            self.attempts.remove(&ip);
        }
    }

    pub(crate) fn sweep_if_due(&mut self, now: Instant, window: Duration) {
        if self
            .last_sweep
            .is_some_and(|last| now.saturating_duration_since(last) < IP_LIMITER_SWEEP_INTERVAL)
        {
            return;
        }
        self.last_sweep = Some(now);
        self.attempts.retain(|_, attempts| {
            while attempts
                .front()
                .is_some_and(|attempt| now.saturating_duration_since(*attempt) >= window)
            {
                attempts.pop_front();
            }
            !attempts.is_empty()
        });
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FixedWindowCount {
    pub(crate) started_at: Instant,
    pub(crate) count: usize,
}

#[derive(Debug, Default)]
pub(crate) struct AssetRequestLimiter {
    pub(crate) windows: HashMap<IpAddr, FixedWindowCount>,
    last_sweep: Option<Instant>,
}

impl AssetRequestLimiter {
    pub(crate) fn allow(
        &mut self,
        ip: IpAddr,
        now: Instant,
        limit: usize,
        window: Duration,
    ) -> bool {
        if limit == 0 {
            return false;
        }
        if let Some(counter) = self.windows.get_mut(&ip) {
            if now.saturating_duration_since(counter.started_at) >= window {
                *counter = FixedWindowCount {
                    started_at: now,
                    count: 1,
                };
                return true;
            }
            if counter.count >= limit {
                return false;
            }
            counter.count += 1;
            return true;
        }

        if self.windows.len() >= MAX_TRACKED_RATE_LIMIT_IPS {
            self.sweep_if_due(now, window);
            if self.windows.len() >= MAX_TRACKED_RATE_LIMIT_IPS {
                return false;
            }
        }
        self.windows.insert(
            ip,
            FixedWindowCount {
                started_at: now,
                count: 1,
            },
        );
        true
    }

    pub(crate) fn sweep_if_due(&mut self, now: Instant, window: Duration) {
        if self
            .last_sweep
            .is_some_and(|last| now.saturating_duration_since(last) < IP_LIMITER_SWEEP_INTERVAL)
        {
            return;
        }
        self.last_sweep = Some(now);
        self.windows
            .retain(|_, counter| now.saturating_duration_since(counter.started_at) < window);
    }
}

#[derive(Debug, Default)]
pub(crate) struct ResourceDownloadLimiter {
    in_flight: HashSet<u64>,
    by_ip: IpWindowLimiter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ResourceDownloadDecision {
    Start,
    AlreadyInFlight,
    Limited,
}

impl ResourceDownloadLimiter {
    pub(crate) fn begin(
        &mut self,
        session: SessionContext,
        now: Instant,
    ) -> ResourceDownloadDecision {
        if self.in_flight.contains(&session.id) {
            return ResourceDownloadDecision::AlreadyInFlight;
        }
        if self.in_flight.len() >= MAX_CONCURRENT_RESOURCE_DOWNLOADS
            || !self.by_ip.allow(
                session.peer_addr.ip(),
                now,
                RESOURCE_DOWNLOADS_PER_IP,
                RESOURCE_DOWNLOAD_WINDOW,
            )
        {
            return ResourceDownloadDecision::Limited;
        }
        self.in_flight.insert(session.id);
        ResourceDownloadDecision::Start
    }

    pub(crate) fn finish(&mut self, session_id: u64) {
        self.in_flight.remove(&session_id);
    }
}
#[derive(Clone, Debug, Default)]
pub(crate) struct StaticPacketCache {
    pub(crate) data: Arc<[Message]>,
    pub(crate) maps: Arc<[Message]>,
    pub(crate) skills: Arc<[Message]>,
    pub(crate) items: Arc<[Message]>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum EffectWireVariant {
    Legacy,
    Modern,
}

impl EffectWireVariant {
    pub(crate) const fn from_client_version(version: u16) -> Self {
        if version > 216 {
            Self::Modern
        } else {
            Self::Legacy
        }
    }

    pub(crate) const fn representative_version(self) -> u16 {
        match self {
            Self::Legacy => 216,
            Self::Modern => 217,
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum AssetCacheKey {
    ResourceSize(u8),
    Icon(u8, i32),
    HdIcon(i32),
    Image(u8, String),
    HdImage(String),
    Effect(u8, i16, EffectWireVariant),
    ItemBackground(u8, i16),
    Map(u8),
    Mob(u8, u8),
}

impl AssetCacheKey {
    pub(crate) fn estimated_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + match self {
                Self::Image(_, name) | Self::HdImage(name) => name.len(),
                _ => 0,
            }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CachedAsset {
    messages: Vec<Message>,
    bytes: usize,
    last_used: u64,
}

#[derive(Debug)]
pub(crate) struct AssetPacketCache {
    entries: HashMap<AssetCacheKey, CachedAsset>,
    total_bytes: usize,
    clock: u64,
    max_bytes: usize,
    max_entries: usize,
}

impl Default for AssetPacketCache {
    fn default() -> Self {
        Self::with_limits(ASSET_CACHE_MAX_BYTES, ASSET_CACHE_MAX_ENTRIES)
    }
}

impl AssetPacketCache {
    pub(crate) fn with_limits(max_bytes: usize, max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            total_bytes: 0,
            clock: 0,
            max_bytes,
            max_entries,
        }
    }

    pub(crate) fn get(&mut self, key: &AssetCacheKey) -> Option<Vec<Message>> {
        self.clock = self.clock.saturating_add(1);
        let entry = self.entries.get_mut(key)?;
        entry.last_used = self.clock;
        Some(entry.messages.clone())
    }

    pub(crate) fn insert(&mut self, key: AssetCacheKey, messages: Vec<Message>) -> bool {
        let bytes = Self::entry_bytes(&key, &messages);
        if self.max_entries == 0 || bytes > self.max_bytes {
            return false;
        }

        if let Some(replaced) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(replaced.bytes);
        }
        while self.entries.len() >= self.max_entries
            || self.total_bytes.saturating_add(bytes) > self.max_bytes
        {
            let Some(lru_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&lru_key) {
                self.total_bytes = self.total_bytes.saturating_sub(evicted.bytes);
            }
        }

        self.clock = self.clock.saturating_add(1);
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            CachedAsset {
                messages,
                bytes,
                last_used: self.clock,
            },
        );
        true
    }

    pub(crate) fn entry_bytes(key: &AssetCacheKey, messages: &[Message]) -> usize {
        const ENTRY_OVERHEAD: usize = 128;
        messages.iter().fold(
            ENTRY_OVERHEAD.saturating_add(key.estimated_bytes()),
            |total, message| {
                total
                    .saturating_add(std::mem::size_of::<Message>())
                    .saturating_add(message.payload.len())
            },
        )
    }

    #[cfg(test)]
    pub(crate) fn contains_key(&self, key: &AssetCacheKey) -> bool {
        self.entries.contains_key(key)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

pub(crate) struct SessionRequestGates {
    shards: [Mutex<HashMap<u64, Arc<Mutex<()>>>>; SESSION_REQUEST_GATE_SHARDS],
}

impl Default for SessionRequestGates {
    fn default() -> Self {
        Self {
            shards: std::array::from_fn(|_| Mutex::new(HashMap::new())),
        }
    }
}

impl SessionRequestGates {
    pub(crate) fn shard(&self, session_id: u64) -> &Mutex<HashMap<u64, Arc<Mutex<()>>>> {
        let shard_count = u64::try_from(SESSION_REQUEST_GATE_SHARDS)
            .expect("session request gate shard count fits u64");
        let index = usize::try_from(session_id % shard_count)
            .expect("session request gate shard index fits usize");
        &self.shards[index]
    }

    pub(crate) fn gate(&self, session_id: u64) -> Arc<Mutex<()>> {
        Arc::clone(
            self.shard(session_id)
                .lock()
                .expect("session request gate shard poisoned")
                .entry(session_id)
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }

    pub(crate) fn remove(&self, session_id: u64) {
        self.shard(session_id)
            .lock()
            .expect("session request gate shard poisoned")
            .remove(&session_id);
    }
}
