use crate::PersistenceError;
use nro_domain::{
    ItemOption, ItemTemplateId, MAX_RADAR_CARDS, PlayerSnapshot, RadarCard, RadarOption,
};
use serde_json::{Value, json};
use std::collections::HashSet;

fn invalid() -> PersistenceError {
    PersistenceError::InvalidData("invalid radar card collection".to_owned())
}

fn number(value: &Value, keys: &[&str]) -> Result<i64, PersistenceError> {
    keys.iter()
        .find_map(|key| value.get(*key))
        .and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()))
        .ok_or_else(invalid)
}

pub fn encode_radar_cards(player: &PlayerSnapshot) -> String {
    serde_json::to_string(
        &player
            .radar_cards
            .iter()
            .map(|card| {
                json!({
                    "id": card.template_id.0,
                    "amount": card.amount,
                    "max": card.max_amount,
                    "level": card.level,
                    "used": u8::from(card.active),
                    "option": card.options.iter().map(|entry| json!({
                        "id": entry.option.option_id,
                        "param": entry.option.param,
                        "activeCard": entry.level,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>(),
    )
    .expect("radar cards contain only JSON numbers and arrays")
}

pub fn decode_radar_cards(encoded: &str) -> Result<Vec<RadarCard>, PersistenceError> {
    let mut value: Value = serde_json::from_str(encoded).map_err(|_| invalid())?;
    if let Some(nested) = value.as_str() {
        value = serde_json::from_str(nested).map_err(|_| invalid())?;
    }
    let entries = value.as_array().ok_or_else(invalid)?;
    if entries.len() > MAX_RADAR_CARDS {
        return Err(invalid());
    }
    let mut cards = Vec::with_capacity(entries.len());
    let mut seen = HashSet::new();
    let mut active_count = 0;
    for entry in entries {
        let mut options = entry
            .get("option")
            .or_else(|| entry.get("options"))
            .cloned()
            .ok_or_else(invalid)?;
        if let Some(nested) = options.as_str() {
            options = serde_json::from_str(nested).map_err(|_| invalid())?;
        }
        let options = options
            .as_array()
            .ok_or_else(invalid)?
            .iter()
            .map(|option| {
                Ok(RadarOption {
                    option: ItemOption {
                        option_id: i16::try_from(number(option, &["id"])?)
                            .map_err(|_| invalid())?,
                        param: i32::try_from(number(option, &["param"])?).map_err(|_| invalid())?,
                    },
                    level: u8::try_from(number(option, &["activeCard", "active", "level"])?)
                        .map_err(|_| invalid())?,
                })
            })
            .collect::<Result<Vec<_>, PersistenceError>>()?;
        let used = entry
            .get("active")
            .and_then(Value::as_bool)
            .map(i64::from)
            .map_or_else(|| number(entry, &["used", "active"]), Ok)?;
        if !(0..=1).contains(&used) {
            return Err(invalid());
        }
        let level = number(entry, &["level"])?;
        if level < -1 {
            return Err(invalid());
        }
        let card = RadarCard {
            template_id: ItemTemplateId(
                i16::try_from(number(entry, &["id"])?).map_err(|_| invalid())?,
            ),
            amount: u8::try_from(number(entry, &["amount"])?).map_err(|_| invalid())?,
            max_amount: u8::try_from(number(entry, &["max"])?).map_err(|_| invalid())?,
            level: u8::try_from(level.max(0)).map_err(|_| invalid())?,
            active: used == 1,
            options,
        };
        card.validate().map_err(|_| invalid())?;
        active_count += usize::from(card.active);
        if !seen.insert(card.template_id) || active_count > 1 {
            return Err(invalid());
        }
        cards.push(card);
    }
    Ok(cards)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY: &str = r#"[{"id":"828","amount":"1","max":"120","level":"-1","used":"1","option":[{"id":6,"param":1000,"active":0}]}]"#;

    #[test]
    fn radar_legacy_string_numbers_and_initial_level_are_preserved() {
        let cards = decode_radar_cards(LEGACY).unwrap();
        assert_eq!(cards[0].template_id, ItemTemplateId(828));
        assert_eq!(cards[0].level, 0);
        assert!(cards[0].active);
        assert_eq!(cards[0].options[0].option.param, 1_000);
    }

    #[test]
    fn radar_rejects_duplicate_active_corrupt_and_oversized_collections() {
        for encoded in [
            LEGACY.replace("120", "0"),
            LEGACY.replace("-1", "3"),
            LEGACY.replace("1000", "-1000"),
            format!(
                "[{},{}]",
                &LEGACY[1..LEGACY.len() - 1],
                &LEGACY[1..LEGACY.len() - 1]
            ),
            format!(
                "[{},{}]",
                &LEGACY[1..LEGACY.len() - 1],
                LEGACY[1..LEGACY.len() - 1].replace("828", "829")
            ),
        ] {
            assert!(decode_radar_cards(&encoded).is_err(), "{encoded}");
        }
    }
}
