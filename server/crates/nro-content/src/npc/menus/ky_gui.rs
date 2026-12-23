use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(30),
        context_id: 0,
        title: "Chợ ký gửi Siêu Thị!".to_owned(),
        options: vec![
            MenuOption {
                label: "Mở chợ".to_owned(),
                action: MenuAction::Custom("consignment_shop".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
