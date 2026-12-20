#![forbid(unsafe_code)]

mod address;
mod config;
mod table;

pub use address::{Address, AddressError};
pub use config::{ConfigError, Share, interpret};
pub use table::{Mount, find};

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn a_file_without_shares_is_refused() {
        for text in ["", "share = []"] {
            let problem = interpret(Path::new("config.toml"), text).expect_err("a refused file");
            assert_eq!(problem.to_string(), "config.toml lists no [[share]]");
        }
    }
}
