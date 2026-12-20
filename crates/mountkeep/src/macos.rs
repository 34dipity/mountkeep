use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mountkeep::{Channel, Mount, Reply, System};
use mountkeep_core::Status;

/// The Mac that runs the program.
#[derive(Debug)]
pub(crate) struct Mac;

impl System for Mac {
    fn mounts(&self) -> io::Result<Vec<Mount>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn answers(&self, _host: &str, _port: u16) -> bool {
        false
    }

    fn mount(&self, _url: &str, _directory: Option<&Path>) -> Status {
        Status::new(libc::ENOTSUP)
    }

    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn sleep(&self, _duration: Duration) {}

    fn launchctl(&self, _arguments: &[&Path]) -> io::Result<Reply> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn program(&self) -> io::Result<PathBuf> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn print(&self, _channel: Channel, _line: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
