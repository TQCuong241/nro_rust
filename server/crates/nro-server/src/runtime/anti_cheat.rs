use crate::logging::{self, Level};
use nro_domain::{PlayerId, Position};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const RATE_WINDOW: Duration = Duration::from_secs(1);
const STRIKE_WINDOW: Duration = Duration::from_secs(10);
/// Generous enough for smooth 60fps movement + client-side speed/Xmap while stopping raw move-packet floods.
const MAX_MOVES_PER_SECOND: usize = 35;
/// Above human/auto skill cadence (even at 4x speed) while stopping raw attack-packet bots.
const MAX_ATTACKS_PER_SECOND: usize = 28;
/// Extreme leaps (> 1800px in < 40ms) recorded as anomaly; only kicks automatically in strict mode.
const EXTREME_LEAP_DISTANCE_PX: i32 = 1_800;
const EXTREME_LEAP_MIN_GAP: Duration = Duration::from_millis(40);
/// Sustained hard violations within `STRIKE_WINDOW` trigger automatic session kick.
const HARD_KICK_STRIKE_THRESHOLD: usize = 15;
const MAX_TRACKED_SESSIONS: usize = 8_192;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AntiCheatMetrics {
    pub alerts: u64,
    pub kicks: u64,
    pub dropped_moves: u64,
    pub dropped_attacks: u64,
    pub strict_mode: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MoveCheckResult {
    Allow,
    Drop,
    Kick,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackCheckResult {
    Allow,
    Drop,
    Kick,
}

#[derive(Debug, Default)]
struct SessionGuardState {
    move_timestamps: VecDeque<Instant>,
    attack_timestamps: VecDeque<Instant>,
    hard_strikes: VecDeque<Instant>,
    last_move_at: Option<Instant>,
    last_position: Option<Position>,
    last_alert_at: Option<Instant>,
}

impl SessionGuardState {
    fn prune_window(queue: &mut VecDeque<Instant>, now: Instant, window: Duration) {
        while queue
            .front()
            .is_some_and(|&ts| now.saturating_duration_since(ts) >= window)
        {
            queue.pop_front();
        }
    }

    fn record_strike(&mut self, now: Instant) -> usize {
        Self::prune_window(&mut self.hard_strikes, now, STRIKE_WINDOW);
        self.hard_strikes.push_back(now);
        self.hard_strikes.len()
    }

    fn should_log_alert(&mut self, now: Instant) -> bool {
        if self
            .last_alert_at
            .is_some_and(|prev| now.saturating_duration_since(prev) < Duration::from_secs(2))
        {
            return false;
        }
        self.last_alert_at = Some(now);
        true
    }
}

#[derive(Debug)]
pub(crate) struct AntiCheatTracker {
    sessions: Mutex<HashMap<u64, SessionGuardState>>,
    strict_mode: AtomicBool,
    alerts: AtomicU64,
    kicks: AtomicU64,
    dropped_moves: AtomicU64,
    dropped_attacks: AtomicU64,
}

impl Default for AntiCheatTracker {
    fn default() -> Self {
        let strict = std::env::var("NRO_ANTICHEAT_STRICT")
            .ok()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on"));
        Self::new(strict)
    }
}

impl AntiCheatTracker {
    #[must_use]
    pub fn new(strict_mode: bool) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            strict_mode: AtomicBool::new(strict_mode),
            alerts: AtomicU64::new(0),
            kicks: AtomicU64::new(0),
            dropped_moves: AtomicU64::new(0),
            dropped_attacks: AtomicU64::new(0),
        }
    }

    pub fn set_strict_mode(&self, enabled: bool) {
        self.strict_mode.store(enabled, Ordering::Release);
    }

    #[must_use]
    pub fn strict_mode(&self) -> bool {
        self.strict_mode.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn snapshot(&self) -> AntiCheatMetrics {
        AntiCheatMetrics {
            alerts: self.alerts.load(Ordering::Relaxed),
            kicks: self.kicks.load(Ordering::Relaxed),
            dropped_moves: self.dropped_moves.load(Ordering::Relaxed),
            dropped_attacks: self.dropped_attacks.load(Ordering::Relaxed),
            strict_mode: self.strict_mode(),
        }
    }

    pub fn on_disconnect(&self, session_id: u64) {
        if let Ok(mut guard) = self.sessions.lock() {
            guard.remove(&session_id);
        }
    }

    /// Resets last known position after a legitimate server teleport/map change/revive.
    pub fn reset_position(&self, session_id: u64, position: Position) {
        if let Ok(mut guard) = self.sessions.lock() {
            if let Some(entry) = guard.get_mut(&session_id) {
                entry.last_position = Some(position);
                entry.last_move_at = Some(Instant::now());
            }
        }
    }

    pub fn check_move(
        &self,
        session_id: u64,
        player_id: PlayerId,
        raw_x: i16,
        raw_y: i16,
        max_x: i16,
        max_y: i16,
    ) -> MoveCheckResult {
        self.check_move_at(session_id, player_id, raw_x, raw_y, max_x, max_y, Instant::now())
    }

    pub(crate) fn check_move_at(
        &self,
        session_id: u64,
        player_id: PlayerId,
        raw_x: i16,
        raw_y: i16,
        max_x: i16,
        max_y: i16,
        now: Instant,
    ) -> MoveCheckResult {
        let mut sessions = self.sessions.lock().expect("anti-cheat lock poisoned");
        if sessions.len() > MAX_TRACKED_SESSIONS && !sessions.contains_key(&session_id) {
            sessions.clear();
        }
        let state = sessions.entry(session_id).or_default();
        SessionGuardState::prune_window(&mut state.move_timestamps, now, RATE_WINDOW);

        // 1. Move packet flood protection
        if state.move_timestamps.len() >= MAX_MOVES_PER_SECOND {
            self.dropped_moves.fetch_add(1, Ordering::Relaxed);
            self.alerts.fetch_add(1, Ordering::Relaxed);
            let strikes = state.record_strike(now);
            if state.should_log_alert(now) {
                logging::event(
                    Level::Warn,
                    "anti_cheat",
                    "move_flood_dropped",
                    &[
                        ("session_id", session_id.to_string()),
                        ("player_id", player_id.to_string()),
                        ("strikes", strikes.to_string()),
                    ],
                );
            }
            if strikes >= HARD_KICK_STRIKE_THRESHOLD {
                self.kicks.fetch_add(1, Ordering::Relaxed);
                return MoveCheckResult::Kick;
            }
            return MoveCheckResult::Drop;
        }
        state.move_timestamps.push_back(now);

        // 2. Extreme out-of-bounds coordinate probe detection
        let oob = i32::from(raw_x) < -500
            || i32::from(raw_x) > i32::from(max_x).saturating_add(500)
            || i32::from(raw_y) < -500
            || (max_y < i16::MAX && i32::from(raw_y) > i32::from(max_y).saturating_add(1_000));
        if oob {
            self.alerts.fetch_add(1, Ordering::Relaxed);
            let strikes = state.record_strike(now);
            if state.should_log_alert(now) {
                logging::event(
                    Level::Warn,
                    "anti_cheat",
                    "move_out_of_bounds",
                    &[
                        ("session_id", session_id.to_string()),
                        ("player_id", player_id.to_string()),
                        ("raw_x", raw_x.to_string()),
                        ("raw_y", raw_y.to_string()),
                        ("strikes", strikes.to_string()),
                    ],
                );
            }
            if strikes >= HARD_KICK_STRIKE_THRESHOLD {
                self.kicks.fetch_add(1, Ordering::Relaxed);
                return MoveCheckResult::Kick;
            }
        }

        // 3. Impossible ultra-fast multi-thousand-pixel teleport spam
        if let (Some(prev_pos), Some(prev_at)) = (state.last_position, state.last_move_at) {
            let dx = (i32::from(raw_x) - i32::from(prev_pos.x)).abs();
            let dy = (i32::from(raw_y) - i32::from(prev_pos.y)).abs();
            if dx.max(dy) > EXTREME_LEAP_DISTANCE_PX
                && now.saturating_duration_since(prev_at) < EXTREME_LEAP_MIN_GAP
            {
                self.alerts.fetch_add(1, Ordering::Relaxed);
                if state.should_log_alert(now) {
                    logging::event(
                        Level::Warn,
                        "anti_cheat",
                        "rapid_teleport_anomaly",
                        &[
                            ("session_id", session_id.to_string()),
                            ("player_id", player_id.to_string()),
                            ("dx", dx.to_string()),
                            ("dy", dy.to_string()),
                        ],
                    );
                }
                if self.strict_mode() {
                    let strikes = state.record_strike(now);
                    self.dropped_moves.fetch_add(1, Ordering::Relaxed);
                    if strikes >= HARD_KICK_STRIKE_THRESHOLD {
                        self.kicks.fetch_add(1, Ordering::Relaxed);
                        return MoveCheckResult::Kick;
                    }
                    return MoveCheckResult::Drop;
                }
            }
        }
        state.last_move_at = Some(now);
        state.last_position = Some(Position { x: raw_x, y: raw_y });
        MoveCheckResult::Allow
    }

    pub fn check_attack(&self, session_id: u64, player_id: PlayerId) -> AttackCheckResult {
        self.check_attack_at(session_id, player_id, Instant::now())
    }

    pub(crate) fn check_attack_at(
        &self,
        session_id: u64,
        player_id: PlayerId,
        now: Instant,
    ) -> AttackCheckResult {
        let mut sessions = self.sessions.lock().expect("anti-cheat lock poisoned");
        if sessions.len() > MAX_TRACKED_SESSIONS && !sessions.contains_key(&session_id) {
            sessions.clear();
        }
        let state = sessions.entry(session_id).or_default();
        SessionGuardState::prune_window(&mut state.attack_timestamps, now, RATE_WINDOW);

        if state.attack_timestamps.len() >= MAX_ATTACKS_PER_SECOND {
            self.dropped_attacks.fetch_add(1, Ordering::Relaxed);
            self.alerts.fetch_add(1, Ordering::Relaxed);
            let strikes = state.record_strike(now);
            if state.should_log_alert(now) {
                logging::event(
                    Level::Warn,
                    "anti_cheat",
                    "attack_flood_dropped",
                    &[
                        ("session_id", session_id.to_string()),
                        ("player_id", player_id.to_string()),
                        ("strikes", strikes.to_string()),
                    ],
                );
            }
            if strikes >= HARD_KICK_STRIKE_THRESHOLD {
                self.kicks.fetch_add(1, Ordering::Relaxed);
                return AttackCheckResult::Kick;
            }
            return AttackCheckResult::Drop;
        }
        state.attack_timestamps.push_back(now);
        AttackCheckResult::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_flood_drops_and_eventually_kicks_sustained_abuser() {
        let tracker = AntiCheatTracker::new(false);
        let t0 = Instant::now();
        for i in 0..MAX_MOVES_PER_SECOND {
            assert_eq!(
                tracker.check_move_at(1, PlayerId(10), 100 + i as i16, 200, 1200, 600, t0),
                MoveCheckResult::Allow
            );
        }
        for _ in 0..(HARD_KICK_STRIKE_THRESHOLD - 1) {
            assert_eq!(
                tracker.check_move_at(1, PlayerId(10), 150, 200, 1200, 600, t0),
                MoveCheckResult::Drop
            );
        }
        assert_eq!(
            tracker.check_move_at(1, PlayerId(10), 150, 200, 1200, 600, t0),
            MoveCheckResult::Kick
        );
        let snap = tracker.snapshot();
        assert_eq!(snap.kicks, 1);
        assert_eq!(snap.dropped_moves, HARD_KICK_STRIKE_THRESHOLD as u64);
    }

    #[test]
    fn attack_flood_drops_excess_and_strict_mode_blocks_extreme_teleport() {
        let tracker = AntiCheatTracker::new(true);
        let t0 = Instant::now();
        assert_eq!(
            tracker.check_move_at(2, PlayerId(20), 100, 200, 3000, 600, t0),
            MoveCheckResult::Allow
        );
        // 2200px leap in 10ms -> blocked in strict mode
        assert_eq!(
            tracker.check_move_at(
                2,
                PlayerId(20),
                2300,
                200,
                3000,
                600,
                t0 + Duration::from_millis(10)
            ),
            MoveCheckResult::Drop
        );
        for _ in 0..MAX_ATTACKS_PER_SECOND {
            assert_eq!(
                tracker.check_attack_at(2, PlayerId(20), t0),
                AttackCheckResult::Allow
            );
        }
        assert_eq!(
            tracker.check_attack_at(2, PlayerId(20), t0),
            AttackCheckResult::Drop
        );
        tracker.on_disconnect(2);
    }
}
