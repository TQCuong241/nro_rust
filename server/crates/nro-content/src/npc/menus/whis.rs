use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(41),
        context_id: 0,
        title: "Thiên Sứ Whis nâng cấp thần bính!".to_owned(),
        options: vec![
            MenuOption {
                label: "Nâng cấp Thần".to_owned(),
                action: MenuAction::Custom("whis_upgrade".to_owned()),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
