use crate::{DomainError, ItemOption, ItemTemplateId, PlayerSnapshot};
use std::collections::HashSet;

pub const MAX_RADAR_LEVEL: u8 = 2;
pub const MAX_RADAR_CARDS: usize = 1_024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RadarOption {
    pub option: ItemOption,
    pub level: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RadarCard {
    pub template_id: ItemTemplateId,
    pub amount: u8,
    pub max_amount: u8,
    pub level: u8,
    pub active: bool,
    pub options: Vec<RadarOption>,
}

impl RadarCard {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.template_id.0 < 0
            || !(1..=127).contains(&self.max_amount)
            || self.amount >= self.max_amount
            || self.level > MAX_RADAR_LEVEL
            || (self.level == 0 && self.amount == 0)
            || (self.level == MAX_RADAR_LEVEL && self.amount != 0)
            || self.options.len() > 127
            || self.options.iter().any(|entry| {
                entry.level > MAX_RADAR_LEVEL
                    || !(0..=255).contains(&entry.option.option_id)
                    || !(0..=i32::from(i16::MAX)).contains(&entry.option.param)
            })
        {
            return Err(DomainError::InvalidQuantity);
        }
        Ok(())
    }
}

impl PlayerSnapshot {
    pub fn validate_radar_cards(&self) -> Result<(), DomainError> {
        if self.radar_cards.len() > MAX_RADAR_CARDS
            || self.radar_cards.iter().filter(|card| card.active).count() > 1
        {
            return Err(DomainError::InvalidQuantity);
        }
        let mut seen = HashSet::with_capacity(self.radar_cards.len());
        for card in &self.radar_cards {
            card.validate()?;
            if !seen.insert(card.template_id) {
                return Err(DomainError::InvalidQuantity);
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn active_radar_options(&self) -> Vec<ItemOption> {
        self.radar_cards
            .iter()
            .find(|card| card.active)
            .into_iter()
            .flat_map(|card| {
                card.options
                    .iter()
                    .filter(move |entry| entry.level == card.level)
                    .map(|entry| entry.option.clone())
            })
            .collect()
    }
}
