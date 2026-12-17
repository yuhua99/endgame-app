//! BLE link to the Endgame sensor stream.

mod ble;

pub use ble::{scan, subscribe, DeviceInfo};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("bluetooth: {0}")]
    Ble(#[from] bluest::Error),
    #[error("no bluetooth adapter")]
    NoAdapter,
    #[error("{0} not found on device")]
    NotFound(&'static str),
    #[error("timed out: {0}")]
    Timeout(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;
