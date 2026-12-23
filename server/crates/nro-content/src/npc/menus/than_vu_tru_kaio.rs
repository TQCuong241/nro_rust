use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(55),
        context_id: 0,
        title: "Thần Vũ Trụ Kaio Phương Bắc!".to_owned(),
        options: vec![
            MenuOption {
                label: "Luyện tập".to_owned(),
                action: MenuAction::Custom("train".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
