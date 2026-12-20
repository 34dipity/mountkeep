#![forbid(unsafe_code)]

mod address;
mod config;
mod table;

pub use address::{Address, AddressError};
pub use config::{ConfigError, MountPoint, Share, interpret, load};
pub use table::{Mount, find};
