#![no_std]
#![forbid(unsafe_code)]

mod ensure;
mod location;
mod status;

pub use ensure::{
    Attempts, Failure, Patience, Pause, Port, Progress, Reach, Verdict, ensure, observe,
};
pub use location::{Located, Sighting, locate};
pub use status::{Refusal, Status, macos};

#[cfg(kani)]
mod proofs;
