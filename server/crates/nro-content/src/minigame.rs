use crate::ContentError;
use nro_domain::PlayerId;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoundOutcome {
    pub winner: PlayerId,
    pub pot: i64,
    pub payout: i64,
    pub house_fee: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MiniGameRound {
    capacity: usize,
    house_fee_basis_points: u16,
    wagers: BTreeMap<PlayerId, i64>,
}

impl MiniGameRound {
    pub fn new(capacity: usize, house_fee_basis_points: u16) -> Result<Self, ContentError> {
        if capacity < 2 || house_fee_basis_points > 10_000 {
            return Err(ContentError::InvalidConfiguration("giới hạn không hợp lệ"));
        }
        Ok(Self {
            capacity,
            house_fee_basis_points,
            wagers: BTreeMap::new(),
        })
    }

    pub fn join(&mut self, player_id: PlayerId, wager: i64) -> Result<(), ContentError> {
        if wager <= 0 {
            return Err(ContentError::InvalidConfiguration(
                "Tiền cược phải lớn hơn 0",
            ));
        }
        if self.wagers.len() >= self.capacity {
            return Err(ContentError::RoundFull);
        }
        if self.wagers.insert(player_id, wager).is_some() {
            return Err(ContentError::AlreadyJoined);
        }
        Ok(())
    }

    pub fn cancel(&mut self, player_id: PlayerId) -> Result<i64, ContentError> {
        self.wagers
            .remove(&player_id)
            .ok_or(ContentError::NotJoined)
    }

    pub fn settle(self, winner: PlayerId) -> Result<RoundOutcome, ContentError> {
        if self.wagers.len() < 2 || !self.wagers.contains_key(&winner) {
            return Err(ContentError::InvalidState("không thể kết thúc ván đấu"));
        }
        let pot = self.wagers.values().try_fold(0_i64, |total, wager| {
            total
                .checked_add(*wager)
                .ok_or(ContentError::ArithmeticOverflow)
        })?;
        let house_fee =
            i64::try_from(i128::from(pot) * i128::from(self.house_fee_basis_points) / 10_000)
                .map_err(|_| ContentError::ArithmeticOverflow)?;
        let payout = pot
            .checked_sub(house_fee)
            .ok_or(ContentError::ArithmeticOverflow)?;
        Ok(RoundOutcome {
            winner,
            pot,
            payout,
            house_fee,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settlement_conserves_the_full_pot() {
        let mut round = MiniGameRound::new(2, 500).unwrap();
        round.join(PlayerId(1), 100).unwrap();
        round.join(PlayerId(2), 300).unwrap();
        let outcome = round.settle(PlayerId(2)).unwrap();
        assert_eq!(outcome.pot, 400);
        assert_eq!(outcome.house_fee, 20);
        assert_eq!(outcome.payout, 380);
        assert_eq!(outcome.payout + outcome.house_fee, outcome.pot);
    }
}
