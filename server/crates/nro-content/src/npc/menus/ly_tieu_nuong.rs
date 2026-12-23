use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(29),
        context_id: 0,
        title: "Lý Tiểu Nương kẹo kéo bao!".to_owned(),
        options: vec![
            MenuOption {
                label: "Chơi Kéo Búa Bao".to_owned(),
                action: MenuAction::Custom("play_kbb".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
