#![forbid(unsafe_code)]

mod address;
mod table;

pub use address::{Address, AddressError};
pub use table::{Mount, find};
