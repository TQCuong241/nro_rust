use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(14),
        context_id: 0,
        title: "Mèo Karin chào bạn! Muốn luyện tập hay nhận đậu?".to_owned(),
        options: vec![
            MenuOption {
                label: "Xin đậu thần".to_owned(),
                action: MenuAction::Custom("karin_pea".to_owned()),
            },
            MenuOption {
                label: "Luyện tập".to_owned(),
                action: MenuAction::Custom("karin_train".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
