use nro_network::NetworkError;
use nro_services::ServiceError;
use std::{fmt, io};

#[derive(Debug)]
pub enum RuntimeError {
    Config(crate::ConfigError),
    Data(nro_data::DataError),
    Persistence(nro_persistence::PersistenceError),
    Service(ServiceError),
    Network(NetworkError),
    World(nro_world::WorldError),
    Io(io::Error),
    WorkerPanic(&'static str),
    ShutdownSaveFailed { attempted: u64, failed: u64 },
    RepositoryRequired(&'static str),
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(error) => error.fmt(formatter),
            Self::Data(error) => error.fmt(formatter),
            Self::Persistence(error) => error.fmt(formatter),
            Self::Service(error) => error.fmt(formatter),
            Self::Network(error) => error.fmt(formatter),
            Self::World(error) => error.fmt(formatter),
            Self::Io(error) => error.fmt(formatter),
            Self::WorkerPanic(worker) => write!(formatter, "{worker} worker panicked"),
            Self::RepositoryRequired(msg) => formatter.write_str(msg),
            Self::ShutdownSaveFailed { attempted, failed } => write!(
                formatter,
                "shutdown persistence failed for {failed} of {attempted} active players"
            ),
        }
    }
}

impl std::error::Error for RuntimeError {}

impl From<crate::ConfigError> for RuntimeError {
    fn from(error: crate::ConfigError) -> Self {
        Self::Config(error)
    }
}
impl From<nro_data::DataError> for RuntimeError {
    fn from(error: nro_data::DataError) -> Self {
        Self::Data(error)
    }
}
impl From<nro_persistence::PersistenceError> for RuntimeError {
    fn from(error: nro_persistence::PersistenceError) -> Self {
        Self::Persistence(error)
    }
}
impl From<ServiceError> for RuntimeError {
    fn from(error: ServiceError) -> Self {
        Self::Service(error)
    }
}
impl From<NetworkError> for RuntimeError {
    fn from(error: NetworkError) -> Self {
        Self::Network(error)
    }
}
impl From<nro_world::WorldError> for RuntimeError {
    fn from(error: nro_world::WorldError) -> Self {
        Self::World(error)
    }
}
impl From<io::Error> for RuntimeError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
