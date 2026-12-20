use clap::Parser;

/// Mounts the network shares a Mac should have, at login and on demand.
#[derive(Debug, Parser)]
#[command(name = "mountkeep", version)]
pub struct Arguments {}
