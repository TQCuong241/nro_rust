use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(11),
        context_id: 0,
        title: "Tàu vũ trụ Calick Namec!".to_owned(),
        options: vec![
            MenuOption {
                label: "Đến Trái Đất".to_owned(),
                action: MenuAction::ChangeMap(MapId(24)),
            },
            MenuOption {
                label: "Đến Xayda".to_owned(),
                action: MenuAction::ChangeMap(MapId(26)),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
