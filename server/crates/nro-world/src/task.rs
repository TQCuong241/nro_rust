use crate::{World, WorldError, WorldResponse};
use std::{
    fmt,
    sync::{Arc, Mutex},
};

type WorldOperation = Box<dyn FnOnce(&mut World) -> Result<WorldResponse, WorldError> + Send>;

#[derive(Clone)]
pub struct WorldTask(Arc<Mutex<Option<WorldOperation>>>);

impl WorldTask {
    pub fn new(
        operation: impl FnOnce(&mut World) -> Result<WorldResponse, WorldError> + Send + 'static,
    ) -> Self {
        Self(Arc::new(Mutex::new(Some(Box::new(operation)))))
    }

    pub(crate) fn execute(self, world: &mut World) -> Result<WorldResponse, WorldError> {
        let operation = self
            .0
            .lock()
            .map_err(|_| WorldError::WorkerPanicked)?
            .take()
            .ok_or(WorldError::CommandCancelled)?;
        operation(world)
    }
}

impl fmt::Debug for WorldTask {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("WorldTask")
    }
}

impl PartialEq for WorldTask {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for WorldTask {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldCommand;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn maintenance_task_runs_once_even_when_command_is_cloned() {
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = Arc::clone(&calls);
        let command = WorldCommand::MaintenanceTask(WorldTask::new(move |_| {
            observed.fetch_add(1, Ordering::Relaxed);
            Ok(WorldResponse::default())
        }));
        let mut world = World::new();
        world.execute(command.clone()).unwrap();
        assert_eq!(world.execute(command), Err(WorldError::CommandCancelled));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
