use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use mountkeep_core::Status;

use crate::system::{Channel, Reply, System};
use crate::table::Mount;

const PROGRAM: &str = "/opt/a&b/mountkeep";

/// A Mac in memory, where sleeping moves the clock.
#[derive(Debug, Default)]
pub(crate) struct Fake {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    now: Duration,
}

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("no poisoned state")
    }
}

impl System for Fake {
    fn mounts(&self) -> io::Result<Vec<Mount>> {
        Ok(Vec::new())
    }

    fn answers(&self, _host: &str, _port: u16) -> bool {
        true
    }

    fn mount(&self, _url: &str, _directory: Option<&Path>) -> Status {
        Status::new(0)
    }

    fn now(&self) -> Duration {
        self.state().now
    }

    fn sleep(&self, duration: Duration) {
        let mut state = self.state();
        state.now = state.now.saturating_add(duration);
    }

    fn launchctl(&self, _arguments: &[&Path]) -> io::Result<Reply> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn program(&self) -> io::Result<PathBuf> {
        Ok(PROGRAM.into())
    }

    fn print(&self, _channel: Channel, _line: &str) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn sleeping_moves_the_clock() {
    let system = Fake::default();
    system.sleep(Duration::from_secs(1));
    system.sleep(Duration::from_secs(2));
    assert_eq!(system.now(), Duration::from_secs(3));
}
