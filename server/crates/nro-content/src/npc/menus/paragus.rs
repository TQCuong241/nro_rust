use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(2),
        context_id: 0,
        title: "Chiến binh Saiyan cần gì?".to_owned(),
        options: vec![
            MenuOption {
                label: "Nhiệm vụ".to_owned(),
                action: MenuAction::Custom("task".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
