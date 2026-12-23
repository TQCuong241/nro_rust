use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(35),
        context_id: 0,
        title: "Bulma Thỏ cửa hàng sự kiện!".to_owned(),
        options: vec![
            MenuOption {
                label: "Cửa hàng sự kiện".to_owned(),
                action: MenuAction::Custom("event_shop".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
