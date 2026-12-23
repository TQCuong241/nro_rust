use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(17),
        context_id: 0,
        title: "Quy Lão Kame chào con!".to_owned(),
        options: vec![
            MenuOption {
                label: "Nói chuyện".to_owned(),
                action: MenuAction::Custom("talk".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
