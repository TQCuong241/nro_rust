use super::context::OpenNpcMenuContext;
use nro_domain::{MapId, NpcTemplateId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OpenNpcMenu {
    pub map: MapId,
    pub npc: NpcTemplateId,
    pub context: OpenNpcMenuContext,
}
