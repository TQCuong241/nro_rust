use crate::{DataError, GameCatalog};
use nro_domain::ItemTemplateId;

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    let Some(costume) = catalog.items.get_mut(&ItemTemplateId(1601)) else {
        return Ok(());
    };
    if costume.item_type != 5 {
        return Err(DataError::InvalidTemplate {
            kind: "item",
            reason: "Mabu child costume ID is assigned to a non-costume item",
        });
    }
    if (costume.head, costume.body, costume.leg) == (-1, -1, -1) {
        costume.head = 1482;
        costume.body = 1483;
        costume.leg = 1484;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ItemTemplate;

    fn costume() -> ItemTemplate {
        ItemTemplate {
            id: ItemTemplateId(1601),
            name: "Mabu child".to_owned(),
            item_type: 5,
            gender: 3,
            description: String::new(),
            level: 1,
            power_required: 0,
            icon_id: 13303,
            part: -1,
            is_up_to_up: false,
            gold: 0,
            gems: 0,
            head: -1,
            body: -1,
            leg: -1,
        }
    }

    #[test]
    fn mabu_costume_registration_restores_the_child_outfit_and_is_idempotent() {
        let mut catalog = GameCatalog::default();
        let item = costume();
        catalog.items.insert(item.id, item);
        register(&mut catalog).unwrap();
        let registered = catalog.items[&ItemTemplateId(1601)].clone();
        assert_eq!(
            (registered.head, registered.body, registered.leg),
            (1482, 1483, 1484)
        );
        assert_eq!(registered.icon_id, 13303);
        register(&mut catalog).unwrap();
        assert_eq!(catalog.items[&ItemTemplateId(1601)], registered);
    }

    #[test]
    fn mabu_costume_registration_preserves_custom_outfits_and_validates_the_item_type() {
        let mut catalog = GameCatalog::default();
        register(&mut catalog).unwrap();
        let mut item = costume();
        item.head = 421;
        item.body = 422;
        item.leg = 423;
        catalog.items.insert(item.id, item.clone());
        register(&mut catalog).unwrap();
        assert_eq!(catalog.items[&item.id], item);
        catalog.items.get_mut(&item.id).unwrap().item_type = 27;
        assert!(register(&mut catalog).is_err());
    }
}
