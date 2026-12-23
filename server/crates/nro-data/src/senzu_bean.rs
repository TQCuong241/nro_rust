use crate::{DataError, GameCatalog};
use nro_domain::{ItemTemplateId, SENZU_BEAN_11_ICON_ID, SENZU_BEAN_11_TEMPLATE_ID};

pub(super) fn register(catalog: &mut GameCatalog) -> Result<(), DataError> {
    let Some(base) = catalog.items.get(&ItemTemplateId(595)).cloned() else {
        return Ok(());
    };
    let name = "Đậu thần cấp 11";
    if catalog
        .items
        .get(&SENZU_BEAN_11_TEMPLATE_ID)
        .is_some_and(|item| item.item_type != 6 || item.level != 11 || item.name != name)
    {
        return Err(DataError::InvalidTemplate {
            kind: "item",
            reason: "Level 11 senzu bean item ID is already assigned to another item",
        });
    }
    let mut bean = catalog
        .items
        .get(&SENZU_BEAN_11_TEMPLATE_ID)
        .cloned()
        .unwrap_or(base);
    bean.id = SENZU_BEAN_11_TEMPLATE_ID;
    bean.name = name.to_owned();
    bean.item_type = 6;
    bean.level = 11;
    bean.icon_id = SENZU_BEAN_11_ICON_ID;
    bean.is_up_to_up = true;
    bean.description = "Hồi 1.000.000 HP và KI. Tăng 15% HP, KI và sức đánh trong 3 phút. Dùng lại làm mới thời gian, không cộng dồn chỉ số.".to_owned();
    catalog.items.insert(bean.id, bean);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ItemTemplate;

    fn catalog() -> GameCatalog {
        let mut catalog = GameCatalog::default();
        catalog.items.insert(
            ItemTemplateId(595),
            ItemTemplate {
                id: ItemTemplateId(595),
                name: "Level 10 bean".to_owned(),
                item_type: 6,
                gender: 3,
                description: "Recovery".to_owned(),
                level: 10,
                power_required: 1,
                icon_id: 241,
                part: -1,
                is_up_to_up: true,
                gold: 0,
                gems: 0,
                head: -1,
                body: -1,
                leg: -1,
            },
        );
        catalog
    }

    #[test]
    fn senzu_bean_11_registration_is_idempotent_and_preserves_level_ten() {
        let mut catalog = catalog();
        let previous = catalog.items[&ItemTemplateId(595)].clone();
        register(&mut catalog).unwrap();
        register(&mut catalog).unwrap();
        let bean = &catalog.items[&SENZU_BEAN_11_TEMPLATE_ID];
        assert_eq!((bean.item_type, bean.level, bean.icon_id), (6, 11, 14_259));
        assert!(bean.description.contains("1.000.000"));
        assert!(bean.description.contains("15%"));
        assert_eq!(catalog.items.len(), 2);
        assert_eq!(catalog.items[&ItemTemplateId(595)], previous);
    }

    #[test]
    fn senzu_bean_11_registration_rejects_collisions_without_overwriting() {
        let mut catalog = catalog();
        let mut other = catalog.items[&ItemTemplateId(595)].clone();
        other.id = SENZU_BEAN_11_TEMPLATE_ID;
        catalog.items.insert(other.id, other.clone());
        assert!(register(&mut catalog).is_err());
        assert_eq!(catalog.items[&other.id], other);
    }

    #[test]
    fn senzu_bean_11_registration_leaves_minimal_catalogs_unchanged() {
        let mut catalog = GameCatalog::default();
        register(&mut catalog).unwrap();
        assert!(catalog.items.is_empty());
    }
}
