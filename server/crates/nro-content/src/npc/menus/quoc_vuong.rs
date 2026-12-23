use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(32),
        context_id: 0,
        title: "Quốc Vương ban thưởng!".to_owned(),
        options: vec![
            MenuOption {
                label: "Nhận thưởng".to_owned(),
                action: MenuAction::Custom("reward".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
