use nro_domain::{MapId, NpcTemplateId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MenuAction {
    OpenShop(i16),
    ChangeMap(MapId),
    StartQuest(i16),
    OpenMinigame(String),
    Custom(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MenuOption {
    pub label: String,
    pub action: MenuAction,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NpcMenu {
    pub map_id: MapId,
    pub npc_id: NpcTemplateId,
    pub context_id: u8,
    pub title: String,
    pub options: Vec<MenuOption>,
}

impl NpcMenu {
    #[must_use]
    pub fn with_context(mut self, context_id: u8) -> Self {
        self.context_id = context_id;
        self
    }
}
