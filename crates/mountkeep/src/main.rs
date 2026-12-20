#[cfg(target_os = "macos")]
mod macos;

use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::Result;
use mountkeep::Outcome;

fn main() -> ExitCode {
    match carry_out() {
        Ok(Outcome::Fulfilled) => ExitCode::SUCCESS,
        Ok(Outcome::Unfulfilled) => ExitCode::FAILURE,
        Err(problem) => {
            let _reported = writeln!(io::stderr().lock(), "mountkeep: {problem:#}");
            ExitCode::FAILURE
        },
    }
}

#[cfg(target_os = "macos")]
fn carry_out() -> Result<Outcome> {
    use anyhow::Context;
    use clap::Parser;

    let arguments = mountkeep::Arguments::parse();
    let home = std::env::home_dir().context("the user has no home directory")?;
    mountkeep::run(arguments, &home, &macos::Mac::new())
}

#[cfg(not(target_os = "macos"))]
fn carry_out() -> Result<Outcome> {
    anyhow::bail!("only macOS has NetFS.framework, which mounts the shares")
}
