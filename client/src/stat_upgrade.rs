use crate::{network::NetworkSession, protocol::build_increase_point, state::GameState};
use crate::clock::Instant;
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub(crate) struct AutoStat {
    pub(crate) index: u8,
    max_batch: i16,
    pending: Option<(Instant, i64, i16)>,
}

impl AutoStat {
    pub(crate) fn new(index: u8) -> Self {
        Self {
            index,
            max_batch: if index == 4 { 1 } else { 100 },
            pending: None,
        }
    }
}

pub(crate) fn value(state: &GameState, index: u8) -> i64 {
    let player = &state.player;
    match index {
        0 => player.hp_base,
        1 => player.mp_base,
        2 => player.damage_base,
        3 => player.def_base,
        _ => i64::from(player.crit_base),
    }
}

pub(crate) fn tick(state: &mut GameState, net: &mut NetworkSession) {
    let Some(mut auto) = state.auto_stat else {
        return;
    };
    let before = value(state, auto.index);
    if let Some((sent, previous, _)) = auto.pending {
        if before <= previous {
            if sent.elapsed() >= Duration::from_secs(3) {
                state.auto_stat = None;
                state.push_info_toast("Đã dừng tự cộng vì máy chủ chưa xác nhận.".to_owned());
            }
            return;
        }
        if sent.elapsed() < Duration::from_millis(250) {
            return;
        }
        auto.pending = None;
        state.auto_stat = Some(auto);
    }
    if state.modal_notice.is_some() || !net.is_connected() {
        return;
    }
    let Some(count) = [100, 10, 1].into_iter().find(|&count| {
        count <= auto.max_batch && stat_cost(state, auto.index, count) <= state.player.potential
    }) else {
        state.auto_stat = None;
        state.push_info_toast("Đã dừng tự cộng vì hết tiềm năng.".to_owned());
        return;
    };
    if net.send(build_increase_point(auto.index as i8, count)) {
        auto.pending = Some((Instant::now(), before, count));
        state.auto_stat = Some(auto);
    }
}

pub(crate) fn rejected(state: &mut GameState, notice: &str) -> bool {
    let Some(auto) = state.auto_stat.as_mut() else {
        return false;
    };
    let Some((_, _, count)) = auto.pending else {
        return false;
    };
    let stat = ["HP", "KI", "Sức đánh", "Giáp", "Chí mạng"][usize::from(auto.index)];
    let at_limit = notice.strip_suffix(" đã đạt giới hạn sức mạnh") == Some(stat);
    if !at_limit && notice != "Bạn không đủ tiềm năng" {
        return false;
    }
    if at_limit && count > 1 {
        auto.max_batch = count / 10;
        auto.pending = None;
    } else {
        state.auto_stat = None;
        state.push_info_toast(notice.to_owned());
    }
    true
}

pub(crate) fn stat_cost(state: &GameState, index: u8, count: i16) -> i64 {
    let player = &state.player;
    let count = i128::from(count.max(1));
    let cost = match index {
        0 | 1 => {
            let base = if index == 0 {
                player.hp_base
            } else {
                player.mp_base
            };
            count * (2 * (i128::from(base) + 1000) + (count - 1) * 20) / 2
        }
        2 => {
            count * (2 * i128::from(player.damage_base) + count - 1) / 2
                * i128::from(if player.damage_point_cost > 0 {
                    player.damage_point_cost
                } else {
                    100
                })
        }
        3 => {
            count * (2 * (500000 + i128::from(player.def_base) * 100000) + (count - 1) * 100000) / 2
        }
        _ => {
            let costs = [
                50000000i64,
                250000000,
                1250000000,
                5000000000,
                15000000000,
                30000000000,
                45000000000,
                60000000000,
                75000000000,
                90000000000,
                110000000000,
                130000000000,
                150000000000,
                170000000000,
            ];
            i128::from(costs[player.crit_base.clamp(0, 13) as usize])
        }
    };
    cost.clamp(0, i128::from(i64::MAX)) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_upgrade_waits_for_confirmation_and_reduces_rejected_batch() {
        let mut state = GameState::new("offline".into(), 0);
        state.player.damage_base = 100;
        state.player.potential = 100_000_000;
        state.auto_stat = Some(AutoStat::new(2));
        let (mut net, sent) = NetworkSession::local();
        tick(&mut state, &mut net);
        tick(&mut state, &mut net);
        assert_eq!(sent.try_recv().unwrap(), build_increase_point(2, 100));
        assert!(sent.try_recv().is_err());
        assert!(rejected(&mut state, "Sức đánh đã đạt giới hạn sức mạnh"));
        tick(&mut state, &mut net);
        assert_eq!(sent.try_recv().unwrap(), build_increase_point(2, 10));
        assert_eq!(state.player.damage_base, 100);
        let auto = state.auto_stat.as_mut().unwrap();
        let pending = auto.pending.as_mut().unwrap();
        pending.0 -= Duration::from_millis(300);
        state.player.damage_base = 110;
        tick(&mut state, &mut net);
        assert_eq!(sent.try_recv().unwrap(), build_increase_point(2, 10));
    }
}
