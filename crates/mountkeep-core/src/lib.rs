#![no_std]
#![forbid(unsafe_code)]

mod location;
mod status;

pub use location::{Located, Sighting, locate};
pub use status::{Refusal, Status, macos};

#[cfg(kani)]
mod proofs;
