use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(45),
        context_id: 0,
        title: "Bò Mộng giao nhiệm vụ!".to_owned(),
        options: vec![
            MenuOption {
                label: "Nhận nhiệm vụ".to_owned(),
                action: MenuAction::Custom("bo_mong_task".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
