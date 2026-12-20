use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use mountkeep::{Channel, Mount, Reply, System};
use mountkeep_core::Status;

/// The Mac that runs the program.
#[derive(Debug)]
pub(crate) struct Mac {
    started: Instant,
}

impl Mac {
    pub(crate) fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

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
        self.started.elapsed()
    }

    fn sleep(&self, duration: Duration) {
        thread::sleep(duration);
    }

    fn launchctl(&self, _arguments: &[&Path]) -> io::Result<Reply> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn program(&self) -> io::Result<PathBuf> {
        std::env::current_exe()
    }

    fn print(&self, _channel: Channel, _line: &str) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_starts_the_running_program() {
        let program = std::env::current_exe().expect("a running program");
        assert!(Mac::new().program().is_ok_and(|path| path == program));
    }

    #[test]
    fn the_clock_advances_by_at_least_a_sleep() {
        let mac = Mac::new();
        let before = mac.now();
        let pause = Duration::from_millis(5);
        mac.sleep(pause);
        assert!(mac.now().saturating_sub(before) >= pause);
    }
}
