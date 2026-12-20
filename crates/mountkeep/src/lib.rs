#![forbid(unsafe_code)]

mod address;
mod agent;
mod config;
mod keeper;
mod run;
mod system;
mod table;

pub use address::{Address, AddressError};
pub use config::{ConfigError, MountPoint, Share, interpret};
pub use run::{Arguments, Outcome, run};
pub use system::{Channel, Reply, System, channel_of};
pub use table::{Mount, find};

#[cfg(test)]
mod tests {
    pub(crate) mod fake;

    use mountkeep_core::{Failure, Verdict};

    use super::*;

    #[test]
    fn only_a_mounted_share_is_reported_on_the_output() {
        for (verdict, channel) in [
            (Verdict::Mounted, "Output"),
            (Verdict::Elsewhere(()), "Error"),
            (Verdict::Occupied(()), "Error"),
            (Verdict::Failed(Failure::NotMounted), "Error"),
        ] {
            assert_eq!(format!("{:?}", channel_of(&verdict)), channel);
        }
    }
}
