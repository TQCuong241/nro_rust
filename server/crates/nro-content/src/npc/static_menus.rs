use super::definitions::{MenuAction, MenuOption, NpcMenu};
use nro_domain::{MapId, NpcTemplateId};

#[must_use]
pub fn transport_menu(
    map_id: i16,
    npc_id: i16,
    context_id: u8,
    targets: &[(&str, i16)],
) -> NpcMenu {
    NpcMenu {
        map_id: MapId(map_id),
        npc_id: NpcTemplateId(npc_id),
        context_id,
        title: "Chỉ cần 1 cái búng tay là tới ngay!".to_owned(),
        options: targets
            .iter()
            .map(|(label, target_map)| MenuOption {
                label: (*label).to_owned(),
                action: MenuAction::ChangeMap(MapId(*target_map)),
            })
            .collect(),
    }
}

#[must_use]
pub fn osin_menu(map_id: i16, options: Vec<(&str, MenuAction)>) -> NpcMenu {
    NpcMenu {
        map_id: MapId(map_id),
        npc_id: NpcTemplateId(44),
        context_id: 0,
        title: "Ta có thể giúp gì cho con?".to_owned(),
        options: options
            .into_iter()
            .map(|(label, action)| MenuOption {
                label: label.to_owned(),
                action,
            })
            .collect(),
    }
}

#[must_use]
pub fn action_menu(
    map_id: i16,
    npc_id: i16,
    title: &str,
    options: Vec<(&str, MenuAction)>,
) -> NpcMenu {
    NpcMenu {
        map_id: MapId(map_id),
        npc_id: NpcTemplateId(npc_id),
        context_id: 0,
        title: title.to_owned(),
        options: options
            .into_iter()
            .map(|(label, action)| MenuOption {
                label: label.to_owned(),
                action,
            })
            .collect(),
    }
}
