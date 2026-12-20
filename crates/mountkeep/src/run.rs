use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::config;
use crate::system::System;

/// Mounts the network shares a Mac should have, at login and on demand.
#[derive(Debug, Parser)]
#[command(name = "mountkeep", version)]
pub struct Arguments {
    /// The file that lists the shares [default: ~/.config/mountkeep/config.toml]
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Report where each share is, and fail unless every one is mounted in place
    Status,
}

/// Whether the Mac is in the state that the command asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Fulfilled,
    Unfulfilled,
}

/// Carries out one command for the user whose home directory is `home`.
pub fn run<S: System>(arguments: Arguments, home: &Path, _system: &S) -> Result<Outcome> {
    let config = match arguments.config {
        Some(path) => path,
        None => home.join(".config").join("mountkeep").join("config.toml"),
    };
    match arguments.action {
        Action::Status => {
            let _shares = config::load(&config)?;
            Ok(Outcome::Unfulfilled)
        },
    }
}

#[cfg(test)]
mod tests {
    use std::iter::once;

    use tempfile::TempDir;

    use super::*;
    use crate::tests::fake::Fake;

    struct Desk {
        system: Fake,
        home: TempDir,
    }

    impl Desk {
        fn new() -> Self {
            Self {
                system: Fake::default(),
                home: tempfile::tempdir().expect("a temporary home"),
            }
        }

        fn run(&self, line: &str) -> String {
            let words = once("mountkeep").chain(line.split_whitespace());
            Arguments::try_parse_from(words)
                .map_err(anyhow::Error::from)
                .and_then(|arguments| run(arguments, self.home.path(), &self.system))
                .map_or_else(
                    |problem| problem.to_string(),
                    |outcome| format!("{outcome:?}"),
                )
        }
    }

    #[test]
    fn a_missing_configuration_is_reported() {
        let desk = Desk::new();
        assert_eq!(
            desk.run("status --config /nonexistent/config.toml"),
            "can't read /nonexistent/config.toml"
        );
        assert_eq!(
            desk.run("status"),
            format!(
                "can't read {}/.config/mountkeep/config.toml",
                desk.home.path().display()
            )
        );
    }
}
