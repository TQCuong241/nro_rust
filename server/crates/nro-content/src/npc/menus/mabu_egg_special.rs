use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(65),
        context_id: 0,
        title: "Quả Trứng Mabu Đặc Biệt!".to_owned(),
        options: vec![
            MenuOption {
                label: "Nở trứng".to_owned(),
                action: MenuAction::Custom("hatch".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
