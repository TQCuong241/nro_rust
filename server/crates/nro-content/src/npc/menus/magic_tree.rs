use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(64),
        context_id: 0,
        title: "Cây đậu thần nhà bạn!".to_owned(),
        options: vec![
            MenuOption {
                label: "Thu hoạch".to_owned(),
                action: MenuAction::Custom("harvest".to_owned()),
            },
            MenuOption {
                label: "Nâng cấp".to_owned(),
                action: MenuAction::Custom("upgrade".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
