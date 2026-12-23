use nro_data::{GameCatalog, ItemTemplate, ShopOfferTemplate, ShopTemplate};
use nro_domain::Gender;
use nro_protocol::{Message, MessageWriter, ProtocolError};

const SHOP_COMMAND: i8 = -44;

pub fn encode_shop(
    catalog: &GameCatalog,
    shop: &ShopTemplate,
    gender: Gender,
    all_gender: bool,
) -> Result<Message, ProtocolError> {
    // Java's persisted shops only have two wire formats. Values 1 and 2 are
    // not alternate versions of the special-shop packet; accepting them here
    // produces a shop the client can open but the server can never purchase
    // from.
    if !matches!(shop.shop_type, 0 | 3) {
        return Err(ProtocolError::InvalidFrame(
            "this shop type has not been migrated",
        ));
    }
    let tabs = visible_tabs(catalog, shop, gender, all_gender);
    let tab_count = u8::try_from(tabs.len())
        .map_err(|_| ProtocolError::InvalidFrame("shop has more than 255 tabs"))?;
    let mut writer = MessageWriter::new();
    writer.write_u8(u8::try_from(shop.shop_type).expect("supported shop type must fit u8"));
    writer.write_u8(tab_count);
    for tab in tabs {
        let name = match shop.tag_name.as_str() {
            "BUA_1H" => "Bùa\n1 giờ".to_owned(),
            "BUA_8H" => "Bùa\n8 giờ".to_owned(),
            "BUA_1M" => "Bùa\n1 tháng".to_owned(),
            _ => vietnamese_shop_tab_name(tab.name),
        };
        writer.write_utf(&name)?;
        let item_count = u8::try_from(tab.offers.len())
            .map_err(|_| ProtocolError::InvalidFrame("shop tab has more than 255 items"))?;
        writer.write_u8(item_count);
        for offer in tab.offers {
            let item = catalog
                .items
                .get(&offer.item_id)
                .ok_or(ProtocolError::InvalidFrame(
                    "shop item template is missing from the catalog",
                ))?;
            writer.write_i16(offer.item_id.0);
            if shop.shop_type == 0 {
                write_normal_price(&mut writer, offer)?;
            } else {
                let icon_item = if offer.icon_item_id.0 == 0 {
                    item
                } else {
                    catalog
                        .items
                        .get(&offer.icon_item_id)
                        .ok_or(ProtocolError::InvalidFrame(
                            "shop icon template is missing from catalog",
                        ))?
                };
                writer.write_i16(icon_item.icon_id);
                writer.write_economy_i64(java_shop_price(offer.cost)?);
            }
            write_options(&mut writer, offer, item.item_type == 5)?;
            writer.write_u8(u8::from(offer.is_new));
            write_appearance(&mut writer, item);
        }
    }
    Ok(writer.into_message(SHOP_COMMAND))
}

fn vietnamese_shop_tab_name(name: &str) -> String {
    name.replace("<>", "\n")
        .replace("\\n", "\n")
        .split('\n')
        .map(|line| match line.trim() {
            "Shop" => "Cửa hàng",
            "Pet" => "Thú cưng",
            "QuocVuong" => "Quốc Vương",
            _ => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn encode_sell_confirmation(
    container: i8,
    slot: i16,
    text: &str,
) -> Result<Message, ProtocolError> {
    let mut writer = MessageWriter::new();
    writer.write_i8(container);
    writer.write_i16(slot);
    writer.write_utf(text)?;
    Ok(writer.into_message(7))
}

fn visible_tabs<'a>(
    catalog: &'a GameCatalog,
    shop: &'a ShopTemplate,
    gender: Gender,
    all_gender: bool,
) -> Vec<VisibleTab<'a>> {
    let gender = gender_code(gender);
    shop.tabs
        .iter()
        .map(|tab| VisibleTab {
            name: &tab.name,
            offers: tab
                .offers
                .iter()
                .filter(|offer| {
                    offer.is_sell
                        && (all_gender
                            || catalog
                                .items
                                .get(&offer.item_id)
                                .is_some_and(|item| item.gender == gender || item.gender > 2))
                })
                .collect(),
        })
        .collect()
}

struct VisibleTab<'a> {
    name: &'a str,
    offers: Vec<&'a ShopOfferTemplate>,
}

fn write_normal_price(
    writer: &mut MessageWriter,
    offer: &ShopOfferTemplate,
) -> Result<(), ProtocolError> {
    match offer.currency_type {
        0 => {
            writer.write_economy_i64(java_shop_price(offer.cost)?);
            writer.write_economy_i64(0);
        }
        1 | 3 | 4 => {
            writer.write_economy_i64(0);
            writer.write_economy_i64(java_shop_price(offer.cost)?);
        }
        _ => return Err(ProtocolError::InvalidFrame("unknown shop currency type")),
    }
    Ok(())
}

fn write_options(
    writer: &mut MessageWriter,
    offer: &ShopOfferTemplate,
    is_costume: bool,
) -> Result<(), ProtocolError> {
    let mut options = offer.options.clone();
    if offer.item_id == nro_domain::van_hon_phien::BANNER_TEMPLATE_ID
        && !options
            .iter()
            .any(|option| option.option_id == nro_domain::van_hon_phien::PROGRESS_OPTION_ID)
    {
        options.push(nro_data::ShopItemOption {
            option_id: nro_domain::van_hon_phien::PROGRESS_OPTION_ID,
            param: 0,
        });
    }
    let count = u8::try_from(options.len())
        .map_err(|_| ProtocolError::InvalidFrame("shop item has more than 255 options"))?;
    writer.write_u8(count);
    if is_costume {
        options.sort_by_key(|option| crate::test_game::costume_option_priority(option.option_id));
    }
    for option in &options {
        writer.write_item_option_id(option.option_id);
        let [_, _, param_high, param_low] = option.param.to_be_bytes();
        writer.write_i16(i16::from_be_bytes([param_high, param_low]));
    }
    Ok(())
}

fn write_appearance(writer: &mut MessageWriter, item: &ItemTemplate) {
    if item.item_type == 5 {
        writer.write_u8(1);
        writer.write_i16(item.head);
        writer.write_i16(item.body);
        writer.write_i16(item.leg);
        writer.write_i16(-1);
    } else {
        writer.write_u8(0);
    }
}

fn gender_code(gender: Gender) -> i8 {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

fn java_shop_price(value: i64) -> Result<i64, ProtocolError> {
    (0..=nro_domain::MAX_GAME_VALUE)
        .contains(&value)
        .then_some(value)
        .ok_or(ProtocolError::InvalidFrame(
            "shop price must be within the currency limit",
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_data::{ItemTemplate, ShopItemOption, ShopTabTemplate};
    use nro_domain::{ItemTemplateId, NpcTemplateId};

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        catalog.items.insert(
            ItemTemplateId(10),
            ItemTemplate {
                id: ItemTemplateId(10),
                name: "Cải trang".to_owned(),
                item_type: 5,
                gender: 3,
                description: String::new(),
                level: 1,
                power_required: 0,
                icon_id: 123,
                part: 0,
                is_up_to_up: true,
                gold: 0,
                gems: 0,
                head: 1,
                body: 2,
                leg: 3,
            },
        );
        catalog
    }

    #[test]
    fn normal_shop_packet_matches_java_price_and_option_order() {
        let catalog = catalog();
        let shop = ShopTemplate {
            id: 1,
            npc_id: NpcTemplateId(7),
            tag_name: "BUNMA".to_owned(),
            shop_type: 0,
            tabs: vec![ShopTabTemplate {
                id: 1,
                name: "Tab".to_owned(),
                index: 1,
                offers: vec![ShopOfferTemplate {
                    item_id: ItemTemplateId(10),
                    icon_item_id: ItemTemplateId(0),
                    currency_type: 1,
                    cost: 12,
                    is_new: true,
                    is_sell: true,
                    options: vec![ShopItemOption {
                        option_id: 50,
                        param: 7,
                    }],
                }],
            }],
        };
        let message = encode_shop(&catalog, &shop, Gender::Earth, false).unwrap();
        assert_eq!(message.command, -44);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), "Tab");
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 10);
        assert_eq!(reader.read_i32().unwrap(), 0);
        assert_eq!(reader.read_i32().unwrap(), 12);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 50);
        assert_eq!(reader.read_i16().unwrap(), 7);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 2);
        assert_eq!(reader.read_i16().unwrap(), 3);
        assert_eq!(reader.read_i16().unwrap(), -1);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn normal_shop_option_parameters_use_original_java_short_narrowing() {
        let offer = ShopOfferTemplate {
            item_id: ItemTemplateId(10),
            icon_item_id: ItemTemplateId(0),
            currency_type: 0,
            cost: 0,
            is_new: true,
            is_sell: true,
            options: [
                i32::MIN,
                -32_769,
                -32_768,
                32_767,
                32_768,
                i32::MAX - 1,
                i32::MAX,
            ]
            .into_iter()
            .map(|param| ShopItemOption {
                option_id: 76,
                param,
            })
            .collect(),
        };
        let mut writer = MessageWriter::new();
        write_options(&mut writer, &offer, true).unwrap();
        let message = writer.into_message(SHOP_COMMAND);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 7);
        for expected in [0, 32_767, -32_768, 32_767, -32_768, -2, -1] {
            assert_eq!(reader.read_u8().unwrap(), 76);
            assert_eq!(reader.read_i16().unwrap(), expected);
        }
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn costume_shop_options_are_sorted_without_mutating_the_offer() {
        let offer = ShopOfferTemplate {
            item_id: ItemTemplateId(10),
            icon_item_id: ItemTemplateId(0),
            currency_type: 0,
            cost: 0,
            is_new: false,
            is_sell: true,
            options: [97, 103, 77, 50]
                .into_iter()
                .map(|option_id| ShopItemOption {
                    option_id,
                    param: 10,
                })
                .collect(),
        };
        for (is_costume, expected) in [(true, [77, 103, 50, 97]), (false, [97, 103, 77, 50])] {
            let mut writer = MessageWriter::new();
            write_options(&mut writer, &offer, is_costume).unwrap();
            let message = writer.into_message(SHOP_COMMAND);
            let mut reader = message.reader();
            assert_eq!(reader.read_u8().unwrap(), 4);
            for option_id in expected {
                assert_eq!(reader.read_u8().unwrap(), option_id);
                assert_eq!(reader.read_i16().unwrap(), 10);
            }
        }
        assert_eq!(offer.options[0].option_id, 97);
    }

    #[test]
    fn sell_confirmation_uses_java_command_seven_envelope() {
        let message = encode_sell_confirmation(1, 4, "Sell?").unwrap();
        assert_eq!(message.command, 7);
        let mut reader = message.reader();
        assert_eq!(reader.read_i8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), 4);
        assert_eq!(reader.read_utf().unwrap(), "Sell?");
    }

    #[test]
    fn gender_filter_keeps_empty_tabs_like_java() {
        let mut catalog = catalog();
        catalog.items.get_mut(&ItemTemplateId(10)).unwrap().gender = 1;
        let shop = ShopTemplate {
            id: 1,
            npc_id: NpcTemplateId(7),
            tag_name: "BUNMA".to_owned(),
            shop_type: 0,
            tabs: vec![ShopTabTemplate {
                id: 1,
                name: "Namek only".to_owned(),
                index: 1,
                offers: vec![ShopOfferTemplate {
                    item_id: ItemTemplateId(10),
                    icon_item_id: ItemTemplateId(0),
                    currency_type: 0,
                    cost: 1,
                    is_new: false,
                    is_sell: true,
                    options: Vec::new(),
                }],
            }],
        };

        let message = encode_shop(&catalog, &shop, Gender::Earth, false).unwrap();
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_utf().unwrap(), "Namek only");
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn undefined_persisted_shop_types_fail_closed() {
        for shop_type in [1, 2] {
            let shop = ShopTemplate {
                id: 1,
                npc_id: NpcTemplateId(7),
                tag_name: "INVALID".to_owned(),
                shop_type,
                tabs: Vec::new(),
            };
            assert!(encode_shop(&catalog(), &shop, Gender::Earth, true).is_err());
        }
    }

    #[test]
    fn wide_economy_shop_prices_cover_limit_and_keep_legacy_saturation() {
        for cost in [
            -1,
            i64::from(i32::MAX) + 1,
            nro_domain::MAX_GAME_VALUE,
            nro_domain::MAX_GAME_VALUE + 1,
        ] {
            let mut shop = ShopTemplate {
                id: 1,
                npc_id: NpcTemplateId(7),
                tag_name: "INVALID_PRICE".to_owned(),
                shop_type: 0,
                tabs: vec![ShopTabTemplate {
                    id: 1,
                    name: "Tab".to_owned(),
                    index: 1,
                    offers: vec![ShopOfferTemplate {
                        item_id: ItemTemplateId(10),
                        icon_item_id: ItemTemplateId(0),
                        currency_type: 0,
                        cost,
                        is_new: false,
                        is_sell: true,
                        options: Vec::new(),
                    }],
                }],
            };
            for shop_type in [0, 3] {
                shop.shop_type = shop_type;
                for currency in [0, 1, 3, 4] {
                    shop.tabs[0].offers[0].currency_type = currency;
                    let encoded = encode_shop(&catalog(), &shop, Gender::Earth, true);
                    if !(0..=nro_domain::MAX_GAME_VALUE).contains(&cost) {
                        assert!(encoded.is_err());
                        continue;
                    }
                    let legacy = encoded.unwrap();
                    let wide = legacy.clone().with_wide_numbers(false, true);
                    assert_eq!(
                        wide.payload.len() - legacy.payload.len(),
                        if shop_type == 0 { 8 } else { 4 }
                    );
                    for (message, is_wide) in [(&legacy, false), (&wide, true)] {
                        let mut reader = message.reader();
                        assert_eq!(reader.read_u8().unwrap(), shop_type as u8);
                        assert_eq!(reader.read_u8().unwrap(), 1);
                        assert_eq!(reader.read_utf().unwrap(), "Tab");
                        assert_eq!(reader.read_u8().unwrap(), 1);
                        assert_eq!(reader.read_i16().unwrap(), 10);
                        let prices = if shop_type == 0 {
                            if currency == 0 {
                                vec![cost, 0]
                            } else {
                                vec![0, cost]
                            }
                        } else {
                            reader.read_i16().unwrap();
                            vec![cost]
                        };
                        for price in prices {
                            if is_wide {
                                assert_eq!(reader.read_i64().unwrap(), price);
                            } else {
                                assert_eq!(
                                    reader.read_i32().unwrap(),
                                    price.min(i64::from(i32::MAX)) as i32
                                );
                            }
                        }
                        assert_eq!(reader.read_u8().unwrap(), 0);
                        assert_eq!(reader.read_u8().unwrap(), 0);
                        reader.read_u8().unwrap();
                        reader.read_i16().unwrap();
                        reader.read_i16().unwrap();
                        reader.read_i16().unwrap();
                        reader.read_i16().unwrap();
                        assert_eq!(reader.remaining(), 0);
                    }
                }
            }
        }
    }
}
