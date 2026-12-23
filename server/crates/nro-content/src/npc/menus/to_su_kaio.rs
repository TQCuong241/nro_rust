use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(62),
        context_id: 0,
        title: "Tổ Sư Kaio Tinh Vân!".to_owned(),
        options: vec![
            MenuOption {
                label: "Học Võ".to_owned(),
                action: MenuAction::Custom("learn_skill".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
