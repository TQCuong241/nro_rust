use crate::{BagItemSelection, ClientRequest, ServiceError, consume_generic_bag_item};
use nro_data::{GameCatalog, RadarTemplate};
use nro_domain::{
    ItemOption, ItemStack, ItemTemplateId, MAX_RADAR_LEVEL, PlayerSnapshot, RadarCard, RadarOption,
};
use nro_protocol::{Message, MessageReader, MessageWriter, ProtocolError};
use serde_json::Value;

pub const NAMEC_RADAR_CARD_ID: ItemTemplateId = ItemTemplateId(1142);
pub const NAMEC_RADAR_FRAGMENT_ID: ItemTemplateId = ItemTemplateId(1800);
pub const LEGACY_NAMEC_RADAR_FRAGMENT_ID: ItemTemplateId = ItemTemplateId(1204);

#[must_use]
pub fn radar_fragment_template_id(card_id: ItemTemplateId) -> ItemTemplateId {
    if card_id == NAMEC_RADAR_CARD_ID {
        NAMEC_RADAR_FRAGMENT_ID
    } else {
        card_id
    }
}

fn invalid_template() -> String {
    "Dữ liệu thẻ Radar không hợp lệ".to_owned()
}

fn number(value: &Value, key: &str) -> Result<i64, String> {
    value
        .get(key)
        .and_then(|entry| entry.as_i64().or_else(|| entry.as_str()?.parse().ok()))
        .ok_or_else(invalid_template)
}

pub fn radar_options(template: &RadarTemplate) -> Result<Vec<RadarOption>, String> {
    let value: Value = serde_json::from_str(&template.options).map_err(|_| invalid_template())?;
    let options = value.as_array().ok_or_else(invalid_template)?;
    let mut parsed = Vec::with_capacity(options.len());
    for entry in options {
        parsed.push(RadarOption {
            option: ItemOption {
                option_id: i16::try_from(number(entry, "id")?).map_err(|_| invalid_template())?,
                param: i32::try_from(number(entry, "param")?).map_err(|_| invalid_template())?,
            },
            level: u8::try_from(number(entry, "activeCard")?).map_err(|_| invalid_template())?,
        });
    }
    let card = RadarCard {
        template_id: ItemTemplateId(i16::try_from(template.id).map_err(|_| invalid_template())?),
        amount: 0,
        max_amount: u8::try_from(template.max).map_err(|_| invalid_template())?,
        level: 1,
        active: false,
        options: parsed,
    };
    card.validate().map_err(|_| invalid_template())?;
    Ok(card.options)
}

pub fn refresh_radar_templates(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
) -> Result<(), String> {
    let mut cards = player.radar_cards.clone();
    for card in &mut cards {
        if let Some(template) = catalog.radars.get(&i32::from(card.template_id.0)) {
            card.options = radar_options(template)?;
            card.max_amount = u8::try_from(template.max).map_err(|_| invalid_template())?;
        } else {
            card.active = false;
            card.options.clear();
        }
        card.validate().map_err(|_| invalid_template())?;
    }
    let mut next = player.clone();
    next.radar_cards = cards;
    next.validate_radar_cards()
        .map_err(|_| invalid_template())?;
    player.radar_cards = next.radar_cards;
    Ok(())
}

pub fn collect_radar_card(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    selection: BagItemSelection,
    now_ms: u64,
) -> Result<ItemTemplateId, String> {
    let fragment_id = crate::selected_bag_item_template_id(player, selection)
        .map_err(|error| error.to_string())?;
    if catalog.items.get(&fragment_id).map(|item| item.item_type) != Some(33) {
        return Err("Vật phẩm này không phải mảnh thẻ sưu tầm".to_owned());
    }
    let template_id = if fragment_id == NAMEC_RADAR_FRAGMENT_ID
        || fragment_id == LEGACY_NAMEC_RADAR_FRAGMENT_ID
    {
        NAMEC_RADAR_CARD_ID
    } else {
        fragment_id
    };
    let template = catalog
        .radars
        .get(&i32::from(template_id.0))
        .ok_or_else(invalid_template)?;
    let options = radar_options(template)?;
    if player
        .radar_cards
        .iter()
        .any(|card| card.template_id == template_id && card.level >= MAX_RADAR_LEVEL)
    {
        return Err("Thẻ này đã đạt cấp tối đa".to_owned());
    }
    let mut next = player.clone();
    consume_generic_bag_item(catalog, &mut next, selection, now_ms)
        .map_err(|error| error.to_string())?;
    let index = if let Some(index) = next
        .radar_cards
        .iter()
        .position(|card| card.template_id == template_id)
    {
        index
    } else {
        next.radar_cards.push(RadarCard {
            template_id,
            amount: 0,
            max_amount: u8::try_from(template.max).map_err(|_| invalid_template())?,
            level: 0,
            active: false,
            options: Vec::new(),
        });
        next.radar_cards.len() - 1
    };
    let card = &mut next.radar_cards[index];
    card.options = options;
    card.max_amount = u8::try_from(template.max).map_err(|_| invalid_template())?;
    card.amount = card.amount.checked_add(1).ok_or_else(invalid_template)?;
    if card.amount >= card.max_amount {
        card.amount = 0;
        card.level += 1;
    }
    next.validate().map_err(|error| error.to_string())?;
    next.refresh_derived_vitals_at(now_ms);
    *player = next;
    Ok(template_id)
}

pub fn grant_namec_radar_fragment(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    now_ms: u64,
) -> Result<(), String> {
    let template = catalog
        .radars
        .get(&i32::from(NAMEC_RADAR_CARD_ID.0))
        .ok_or_else(invalid_template)?;
    radar_options(template)?;
    if catalog
        .items
        .get(&NAMEC_RADAR_FRAGMENT_ID)
        .map(|item| item.item_type)
        != Some(33)
    {
        return Err(invalid_template());
    }
    let mut next = player.clone();
    crate::add_item(
        catalog,
        &mut next.inventory,
        next.inventory_capacity,
        &mut next.inventory_slot_created_at_ms,
        ItemStack {
            slot: 0,
            template_id: NAMEC_RADAR_FRAGMENT_ID,
            quantity: 1,
            options: Vec::new(),
            created_at_ms: now_ms,
        },
    )
    .map_err(|error| format!("Không thể nhận mảnh thẻ Rồng Thần Namec: {error}"))?;
    next.validate().map_err(|error| error.to_string())?;
    *player = next;
    Ok(())
}

pub fn toggle_radar_card(
    catalog: &GameCatalog,
    player: &mut PlayerSnapshot,
    id: i16,
    now_ms: u64,
) -> Result<(), String> {
    if !catalog.radars.contains_key(&i32::from(id)) {
        return Err(invalid_template());
    }
    let mut next = player.clone();
    refresh_radar_templates(catalog, &mut next)?;
    let index = next
        .radar_cards
        .iter()
        .position(|card| card.template_id.0 == id)
        .ok_or_else(|| "Bạn chưa sưu tầm thẻ này".to_owned())?;
    if !next.radar_cards[index].active && next.radar_cards.iter().any(|card| card.active) {
        return Err("Chỉ được sử dụng một thẻ Radar cùng lúc; hãy tắt thẻ đang dùng".to_owned());
    }
    next.radar_cards[index].active = !next.radar_cards[index].active;
    next.validate().map_err(|error| error.to_string())?;
    next.refresh_derived_vitals_at(now_ms);
    *player = next;
    Ok(())
}

pub(crate) fn decode_request(
    reader: &mut MessageReader<'_>,
) -> Result<ClientRequest, ServiceError> {
    let card_id = match reader.read_u8()? {
        0 => None,
        1 => {
            let id = reader.read_i16()?;
            if id < 0 {
                return Err(ProtocolError::InvalidFrame("negative radar card ID").into());
            }
            Some(id)
        }
        _ => return Err(ProtocolError::InvalidFrame("unknown radar action").into()),
    };
    if reader.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("radar request has trailing payload").into());
    }
    Ok(ClientRequest::Radar { card_id })
}

pub fn encode_radar_collection(
    catalog: &GameCatalog,
    player: &PlayerSnapshot,
) -> Result<Message, ProtocolError> {
    let mut templates = catalog.radars.values().collect::<Vec<_>>();
    templates.sort_by_key(|template| template.id);
    let mut writer = MessageWriter::new();
    writer.write_u8(0);
    writer.write_i16(
        i16::try_from(templates.len())
            .map_err(|_| ProtocolError::InvalidFrame("too many radar cards"))?,
    );
    for template in templates {
        let fail = || ProtocolError::InvalidFrame("invalid radar template");
        let options = radar_options(template).map_err(|_| fail())?;
        let card = player
            .radar_cards
            .iter()
            .find(|card| i32::from(card.template_id.0) == template.id);
        writer.write_i16(i16::try_from(template.id).map_err(|_| fail())?);
        writer.write_i16(i16::try_from(template.icon_id).map_err(|_| fail())?);
        writer.write_i8(template.rank);
        writer.write_u8(card.map_or(0, |card| card.amount));
        writer.write_u8(u8::try_from(template.max).map_err(|_| fail())?);
        writer.write_u8(u8::try_from(template.radar_type).map_err(|_| fail())?);
        match template.radar_type {
            0 => writer.write_i16(i16::try_from(template.mob_id).map_err(|_| fail())?),
            1 => {
                let body: Value = serde_json::from_str(&template.body).map_err(|_| fail())?;
                let parts = body
                    .as_array()
                    .and_then(|array| array.first())
                    .ok_or_else(fail)?;
                for key in ["head", "body", "leg", "bag"] {
                    writer.write_i16(
                        i16::try_from(number(parts, key).map_err(|_| fail())?)
                            .map_err(|_| fail())?,
                    );
                }
            }
            _ => return Err(fail()),
        }
        writer.write_utf(&template.name)?;
        writer.write_utf(&template.info)?;
        writer.write_i8(card.map_or(0, |card| {
            if card.level == 0 {
                -1
            } else {
                card.level as i8
            }
        }));
        writer.write_u8(u8::from(card.is_some_and(|card| card.active)));
        writer.write_u8(options.len() as u8);
        for entry in options {
            writer.write_item_option_id(entry.option.option_id);
            writer.write_i16(entry.option.param as i16);
            writer.write_u8(entry.level);
        }
    }
    Ok(writer.into_message(127))
}

pub fn encode_radar_card_updates(card: &RadarCard) -> Vec<Message> {
    let mut used = MessageWriter::new();
    used.write_u8(1);
    used.write_i16(card.template_id.0);
    used.write_u8(u8::from(card.active));
    let mut level = MessageWriter::new();
    level.write_u8(2);
    level.write_i16(card.template_id.0);
    level.write_i8(if card.level == 0 {
        -1
    } else {
        card.level as i8
    });
    let mut amount = MessageWriter::new();
    amount.write_u8(3);
    amount.write_i16(card.template_id.0);
    amount.write_u8(card.amount);
    amount.write_u8(card.max_amount);
    vec![
        used.into_message(127),
        level.into_message(127),
        amount.into_message(127),
    ]
}

#[cfg(test)]
#[path = "radar_tests.rs"]
mod tests;
