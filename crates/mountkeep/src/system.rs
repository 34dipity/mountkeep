use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mountkeep_core::{Status, Verdict};

use crate::table::Mount;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Output,
    Error,
}

#[must_use]
pub const fn channel_of<M>(verdict: &Verdict<M>) -> Channel {
    match verdict {
        Verdict::Mounted => Channel::Output,
        Verdict::Elsewhere(_) | Verdict::Occupied(_) | Verdict::Failed(_) => Channel::Error,
    }
}

/// What a finished `launchctl` call said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub succeeded: bool,
    pub message: String,
}

/// Everything the program asks of macOS.
pub trait System: Sync {
    /// The mount table from the oldest mount to the newest, read without asking any file server.
    fn mounts(&self) -> io::Result<Vec<Mount>>;
    /// Whether the server accepts a connection within a few seconds.
    fn answers(&self, host: &str, port: u16) -> bool;
    /// Mounts the URL at `directory`, or below `/Volumes` without one, and never opens a dialog.
    fn mount(&self, url: &str, directory: Option<&Path>) -> Status;
    /// Finishes `work` before another program of the user starts its own work on the same share.
    fn alone<T>(&self, _share: &str, work: impl FnOnce() -> T) -> io::Result<T> {
        Ok(work())
    }
    /// The time since a fixed moment before the program's first question.
    fn now(&self) -> Duration;
    fn sleep(&self, duration: Duration);
    fn launchctl(&self, arguments: &[&Path]) -> io::Result<Reply>;
    /// The path of the running executable.
    fn program(&self) -> io::Result<PathBuf>;
    fn print(&self, channel: Channel, line: &str) -> io::Result<()>;
}
