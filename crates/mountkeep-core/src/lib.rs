#![no_std]
#![forbid(unsafe_code)]

mod status;

pub use status::{Refusal, Status, macos};

#[cfg(kani)]
mod proofs;
