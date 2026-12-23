use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(39),
        context_id: 0,
        title: "Quốc Vương Tranh Ngọc Nam Cực!".to_owned(),
        options: vec![
            MenuOption {
                label: "Vào sự kiện".to_owned(),
                action: MenuAction::Custom("tranh_ngoc".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
