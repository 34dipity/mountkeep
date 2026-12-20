use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use mountkeep::{Channel, Mount, Reply, System};
use mountkeep_core::Status;

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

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

    fn answers(&self, host: &str, port: u16) -> bool {
        match (host, port).to_socket_addrs() {
            Ok(mut candidates) => candidates
                .any(|candidate| TcpStream::connect_timeout(&candidate, PROBE_TIMEOUT).is_ok()),
            Err(_) => false,
        }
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
    use std::net::{TcpListener, TcpStream};

    use super::*;

    #[test]
    fn a_listening_port_answers_and_the_port_of_a_client_does_not() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
        let listening = listener.local_addr().expect("a bound address");
        let client = TcpStream::connect(listening).expect("a connection");
        let never_listening = client.local_addr().expect("a bound address");
        let mac = Mac::new();
        assert!(mac.answers("127.0.0.1", listening.port()));
        assert!(!mac.answers("127.0.0.1", never_listening.port()));
        assert!(!mac.answers("no-such-host.invalid", listening.port()));
    }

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
