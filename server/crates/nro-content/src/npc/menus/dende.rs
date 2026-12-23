use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(4),
        context_id: 0,
        title: "Cửa hàng Dende xin chào!".to_owned(),
        options: vec![
            MenuOption {
                label: "Cửa hàng".to_owned(),
                action: MenuAction::OpenShop(1),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
