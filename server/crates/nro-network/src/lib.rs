//! TCP sessions and the byte-for-byte NRO frame codec.

mod cipher;
mod codec;
mod error;
#[cfg(not(target_arch = "wasm32"))]
mod server;
#[cfg(not(target_arch = "wasm32"))]
mod session;

pub use cipher::{CipherState, encode_key_payload};
pub use codec::FrameCodec;
pub use error::NetworkError;
#[cfg(not(target_arch = "wasm32"))]
pub use server::{
    NetworkMetrics, NetworkMetricsHandle, ServerConfig, SessionContext, SessionHandler,
    SessionSender, TcpGameServer,
};
#[cfg(not(target_arch = "wasm32"))]
pub use session::SessionIo;
