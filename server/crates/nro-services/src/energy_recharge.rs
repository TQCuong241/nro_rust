use nro_domain::PlayerId;
use std::time::Duration;

pub const MAX_RECHARGE_TICKS: u32 = 10;
pub const RECHARGE_TICK_INTERVAL: Duration = Duration::from_secs(1);
pub const RECHARGE_TICK_INTERVAL_MS: u64 = 1_000;

#[must_use]
pub const fn charge_percent(skill_point: i32) -> i64 {
    let point = if skill_point < 1 { 1 } else { skill_point };
    (point as i64) + 3
}

#[must_use]
pub fn calculate_tick_recovery(max_hp: i64, max_mp: i64, skill_point: i32) -> (i64, i64) {
    let percent = charge_percent(skill_point);
    let hp = (max_hp / 100).saturating_mul(percent);
    let mp = (max_mp / 100).saturating_mul(percent);
    (hp, mp)
}

#[must_use]
pub const fn is_vitals_full(hp: i64, max_hp: i64, mp: i64, max_mp: i64) -> bool {
    hp >= max_hp && mp >= max_mp
}

#[must_use]
pub const fn should_chat(tick: u32) -> bool {
    tick > 0 && (tick - 1).is_multiple_of(3)
}

#[must_use]
pub fn chat_message(current_hp: i64, max_hp: i64) -> String {
    let percent = if max_hp <= 0 {
        100
    } else {
        ((current_hp.saturating_mul(100)) / max_hp).clamp(0, 100)
    };
    format!("Ph\u{1ee5}c h\u{1ed3}i n\u{103}ng l\u{1b0}\u{1ee3}ng {percent}%")
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RechargeStepResult {
    Healed {
        hp_recovered: i64,
        mp_recovered: i64,
        new_hp: i64,
        new_mp: i64,
        chat: Option<String>,
        ticks_completed: u32,
        is_final_tick: bool,
    },
    VitalsAlreadyFull,
    MaxTicksReached,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnergyRechargeSession {
    pub session_id: u64,
    pub player_id: PlayerId,
    pub skill_point: i32,
    pub skill_id: i16,
    pub ticks_completed: u32,
    pub started_at_ms: u64,
    pub last_tick_at_ms: u64,
}

impl EnergyRechargeSession {
    #[must_use]
    pub fn new(
        session_id: u64,
        player_id: PlayerId,
        skill_point: i32,
        skill_id: i16,
        started_at_ms: u64,
    ) -> Self {
        Self {
            session_id,
            player_id,
            skill_point: skill_point.max(1),
            skill_id,
            ticks_completed: 0,
            started_at_ms,
            last_tick_at_ms: started_at_ms,
        }
    }

    #[must_use]
    pub fn is_due(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.last_tick_at_ms) >= RECHARGE_TICK_INTERVAL_MS
    }

    pub fn step(
        &mut self,
        current_hp: i64,
        max_hp: i64,
        current_mp: i64,
        max_mp: i64,
        now_ms: u64,
    ) -> RechargeStepResult {
        self.step_with_percent(
            current_hp,
            max_hp,
            current_mp,
            max_mp,
            now_ms,
            charge_percent(self.skill_point),
        )
    }

    pub fn step_with_percent(
        &mut self,
        current_hp: i64,
        max_hp: i64,
        current_mp: i64,
        max_mp: i64,
        now_ms: u64,
        percent: i64,
    ) -> RechargeStepResult {
        if self.ticks_completed >= MAX_RECHARGE_TICKS {
            return RechargeStepResult::MaxTicksReached;
        }
        if is_vitals_full(current_hp, max_hp, current_mp, max_mp) {
            return RechargeStepResult::VitalsAlreadyFull;
        }

        let hp_rec = (max_hp / 100).saturating_mul(percent);
        let mp_rec = (max_mp / 100).saturating_mul(percent);
        let new_hp = current_hp.saturating_add(hp_rec).min(max_hp);
        let new_mp = current_mp.saturating_add(mp_rec).min(max_mp);

        self.ticks_completed = self.ticks_completed.saturating_add(1);
        self.last_tick_at_ms = now_ms;

        let chat = if should_chat(self.ticks_completed) {
            Some(chat_message(new_hp, max_hp))
        } else {
            None
        };

        let is_final_tick = self.ticks_completed >= MAX_RECHARGE_TICKS;

        RechargeStepResult::Healed {
            hp_recovered: hp_rec,
            mp_recovered: mp_rec,
            new_hp,
            new_mp,
            chat,
            ticks_completed: self.ticks_completed,
            is_final_tick,
        }
    }
}

#[cfg(test)]
#[path = "charging_component_tests.rs"]
mod charging_component_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_charge_scales_with_skill_level() {
        assert_eq!(charge_percent(1), 4);
        assert_eq!(charge_percent(2), 5);
        assert_eq!(charge_percent(7), 10);
    }

    #[test]
    fn current_world_percent_controls_recharge_and_chat_without_rewriting_starting_point() {
        for (starting_point, current_percent, recovered_hp, recovered_mp, hp, mp, chat) in [
            (1, 10, 100, 120, 400, 820, "Phục hồi năng lượng 39%"),
            (7, 4, 40, 48, 340, 748, "Phục hồi năng lượng 33%"),
        ] {
            let mut recharge =
                EnergyRechargeSession::new(701, PlayerId(101), starting_point, 56, 0);
            let result = recharge.step_with_percent(300, 1003, 700, 1207, 1000, current_percent);
            assert_eq!(
                result,
                RechargeStepResult::Healed {
                    hp_recovered: recovered_hp,
                    mp_recovered: recovered_mp,
                    new_hp: hp,
                    new_mp: mp,
                    chat: Some(chat.to_owned()),
                    ticks_completed: 1,
                    is_final_tick: false,
                }
            );
            assert_eq!(recharge.skill_point, starting_point);
            assert_eq!(recharge.last_tick_at_ms, 1000);
        }
    }

    #[test]
    fn exact_ten_ticks_and_stops() {
        let mut session = EnergyRechargeSession::new(1, PlayerId(100), 1, 8, 0);
        let max_hp = 100_000;
        let max_mp = 100_000;
        let mut hp = 10_000;
        let mut mp = 10_000;

        for tick in 1..=MAX_RECHARGE_TICKS {
            let now_ms = (tick as u64) * 1000;
            let result = session.step(hp, max_hp, mp, max_mp, now_ms);
            match result {
                RechargeStepResult::Healed {
                    new_hp,
                    new_mp,
                    ticks_completed,
                    is_final_tick,
                    ..
                } => {
                    hp = new_hp;
                    mp = new_mp;
                    assert_eq!(ticks_completed, tick);
                    if tick == 10 {
                        assert!(is_final_tick);
                    } else {
                        assert!(!is_final_tick);
                    }
                }
                _ => panic!("Expected healed at tick {tick}"),
            }
        }

        // 11th step must report max ticks reached
        let result = session.step(hp, max_hp, mp, max_mp, 11_000);
        assert_eq!(result, RechargeStepResult::MaxTicksReached);
        assert_eq!(session.ticks_completed, 10);
    }

    #[test]
    fn stops_on_the_update_after_hp_and_ki_become_full() {
        let mut session = EnergyRechargeSession::new(1, PlayerId(100), 7, 8, 0); // 10% per tick
        let max_hp = 1_000;
        let max_mp = 1_000;
        let mut hp = 950;
        let mut mp = 950;

        let result = session.step(hp, max_hp, mp, max_mp, 1_000);
        match result {
            RechargeStepResult::Healed {
                new_hp,
                new_mp,
                ticks_completed,
                is_final_tick,
                ..
            } => {
                hp = new_hp;
                mp = new_mp;
                assert_eq!(hp, 1_000);
                assert_eq!(mp, 1_000);
                assert_eq!(ticks_completed, 1);
                assert!(!is_final_tick);
            }
            _ => panic!("Expected healed before the next full-vitals update"),
        }

        let next = session.step(hp, max_hp, mp, max_mp, 2_000);
        assert_eq!(next, RechargeStepResult::VitalsAlreadyFull);
    }

    #[test]
    fn chat_messages_emitted_every_three_ticks() {
        assert!(!should_chat(0));
        assert!(should_chat(1));
        assert!(!should_chat(2));
        assert!(!should_chat(3));
        assert!(should_chat(4));
        assert!(!should_chat(5));
        assert!(!should_chat(6));
        assert!(should_chat(7));
        assert!(!should_chat(8));
        assert!(!should_chat(9));
        assert!(should_chat(10));
    }
}
