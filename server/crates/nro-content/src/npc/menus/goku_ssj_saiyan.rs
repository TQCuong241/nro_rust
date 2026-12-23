use super::super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn menu(map_id: MapId) -> NpcMenu {
    NpcMenu {
        map_id,
        npc_id: NpcTemplateId(26),
        context_id: 0,
        title: "Goku Siêu Saiyan Saiyan!".to_owned(),
        options: vec![
            MenuOption {
                label: "Về nhà".to_owned(),
                action: MenuAction::ChangeMap(MapId(23)),
            },
            MenuOption {
                label: "Từ chối".to_owned(),
                action: MenuAction::Custom("close".to_owned()),
            },
        ],
    }
}
