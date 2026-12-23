use super::context::OpenNpcMenuContext;
use super::session::OpenNpcMenu;
use nro_domain::{MapId, NpcTemplateId};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Default)]
pub struct NpcRouter {
    open_menus: Mutex<HashMap<u64, OpenNpcMenu>>,
}

impl NpcRouter {
    pub fn insert(
        &self,
        session_id: u64,
        map: MapId,
        npc: NpcTemplateId,
        context: OpenNpcMenuContext,
    ) {
        let mut lock = self.open_menus.lock().expect("NpcRouter lock poisoned");
        lock.insert(session_id, OpenNpcMenu { map, npc, context });
    }

    pub fn remove(&self, session_id: u64) -> Option<OpenNpcMenu> {
        let mut lock = self.open_menus.lock().expect("NpcRouter lock poisoned");
        lock.remove(&session_id)
    }

    pub fn get(&self, session_id: u64) -> Option<OpenNpcMenu> {
        let lock = self.open_menus.lock().expect("NpcRouter lock poisoned");
        lock.get(&session_id).copied()
    }

    pub fn clear(&self, session_id: u64) {
        let mut lock = self.open_menus.lock().expect("NpcRouter lock poisoned");
        lock.remove(&session_id);
    }
}
