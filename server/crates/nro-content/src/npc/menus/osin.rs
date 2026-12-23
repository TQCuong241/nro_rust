use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(44),
        context_id: 0,
        title: "Osin Thần Vũ Trụ!".to_owned(),
        options: vec![
            MenuOption {
                label: "Đến Kaio".to_owned(),
                action: MenuAction::ChangeMap(MapId(48)),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
