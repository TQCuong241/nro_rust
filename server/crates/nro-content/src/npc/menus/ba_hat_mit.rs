use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(21),
        context_id: 0,
        title: "Bà Hạt Mít sẵn sàng nâng cấp trang bị!".to_owned(),
        options: vec![
            MenuOption {
                label: "Pha lê hóa".to_owned(),
                action: MenuAction::Custom("pha_le_hoa".to_owned()),
            },
            MenuOption {
                label: "Cửa hàng bùa".to_owned(),
                action: MenuAction::Custom("charm_shop".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
