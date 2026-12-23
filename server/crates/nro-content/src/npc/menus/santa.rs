use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(66),
        context_id: 0,
        title: "Ông Già Noel Santa!".to_owned(),
        options: vec![
            MenuOption {
                label: "Nhận quà Noel".to_owned(),
                action: MenuAction::Custom("santa_gift".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
