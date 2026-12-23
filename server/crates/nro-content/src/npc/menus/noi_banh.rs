use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(33),
        context_id: 0,
        title: "Nồi bánh chưng ngày tết!".to_owned(),
        options: vec![
            MenuOption {
                label: "Nấu bánh té́t".to_owned(),
                action: MenuAction::Custom("banh_tet".to_owned()),
            },
            MenuOption {
                label: "Nấu bánh chưng".to_owned(),
                action: MenuAction::Custom("banh_chung".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
