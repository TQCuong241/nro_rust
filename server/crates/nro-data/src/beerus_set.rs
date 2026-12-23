use crate::{DataError, GameCatalog, ItemOptionTemplate};
use nro_domain::BEERUS_SET_OPTION_IDS;

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    let definitions = [
        "Set Thần hủy diệt Beerus",
        "$[2] Tăng 20% sức đánh và sát thương chí mạng",
        "$[4] Tăng 35% sức đánh và sát thương chí mạng",
        "$[5] Tăng 60% sức đánh và sát thương chí mạng",
    ];
    for (id, name) in BEERUS_SET_OPTION_IDS.into_iter().zip(definitions) {
        if catalog
            .item_options
            .iter()
            .any(|option| option.id == id && option.name != name)
        {
            return Err(DataError::InvalidTemplate {
                kind: "item option",
                reason: "Beerus set option ID is already assigned to another option",
            });
        }
    }
    for id in 0..=BEERUS_SET_OPTION_IDS[3] {
        if catalog.item_options.iter().any(|option| option.id == id) {
            continue;
        }
        let definition = BEERUS_SET_OPTION_IDS
            .iter()
            .position(|expected| *expected == id);
        catalog.item_options.push(ItemOptionTemplate {
            id,
            name: definition.map_or_else(String::new, |index| definitions[index].to_owned()),
            option_type: if definition.is_some_and(|index| index > 0) {
                10
            } else {
                0
            },
        });
    }
    catalog.item_options.sort_by_key(|option| option.id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beerus_catalog_options_are_dense_idempotent_and_do_not_overwrite_existing_options() {
        let mut catalog = GameCatalog::default();
        catalog.item_options.push(ItemOptionTemplate {
            id: 42,
            name: "Existing option".to_owned(),
            option_type: 7,
        });
        register(&mut catalog).unwrap();
        let options = catalog.item_options.clone();
        register(&mut catalog).unwrap();
        assert_eq!(catalog.item_options, options);
        assert_eq!(options.len(), 277);
        assert_eq!(options[42].name, "Existing option");
        for (index, option) in options.iter().enumerate() {
            assert_eq!(usize::try_from(option.id).unwrap(), index);
        }
        assert_eq!(options[273].name, "Set Thần hủy diệt Beerus");
        for (id, percent) in [(274, 20), (275, 35), (276, 60)] {
            assert!(options[id].name.contains(&format!("{percent}%")));
            assert_eq!(options[id].option_type, 10);
        }
    }

    #[test]
    fn beerus_catalog_rejects_conflicting_ids_without_mutation() {
        let mut catalog = GameCatalog::default();
        catalog.item_options.push(ItemOptionTemplate {
            id: 273,
            name: "Unrelated set".to_owned(),
            option_type: 0,
        });
        let before = catalog.item_options.clone();
        assert!(register(&mut catalog).is_err());
        assert_eq!(catalog.item_options, before);
    }
}
