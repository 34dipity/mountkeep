mod netfs;
mod table;

use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use mountkeep::{Channel, Mount, Reply, System};
use mountkeep_core::Status;

const LAUNCHCTL: &str = "/bin/launchctl";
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

/// The file that the programs of one user lock in turn for a share.
fn turns(share: &str) -> PathBuf {
    let mut name = DefaultHasher::new();
    share.hash(&mut name);
    std::env::temp_dir().join(format!("mountkeep-{:016x}.lock", name.finish()))
}

impl System for Mac {
    fn mounts(&self) -> io::Result<Vec<Mount>> {
        table::read()
    }

    fn answers(&self, host: &str, port: u16) -> bool {
        match (host, port).to_socket_addrs() {
            Ok(mut candidates) => candidates
                .any(|candidate| TcpStream::connect_timeout(&candidate, PROBE_TIMEOUT).is_ok()),
            Err(_) => false,
        }
    }

    fn mount(&self, url: &str, directory: Option<&Path>) -> Status {
        netfs::mount(url, directory)
    }

    fn alone<T>(&self, share: &str, work: impl FnOnce() -> T) -> io::Result<T> {
        let turn = File::options()
            .append(true)
            .create(true)
            .open(turns(share))?;
        turn.lock()?;
        Ok(work())
    }

    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    fn sleep(&self, duration: Duration) {
        thread::sleep(duration);
    }

    fn launchctl(&self, arguments: &[&Path]) -> io::Result<Reply> {
        let output = Command::new(LAUNCHCTL)
            .args(arguments)
            .stdin(Stdio::null())
            .output()?;
        Ok(Reply {
            succeeded: output.status.success(),
            message: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn program(&self) -> io::Result<PathBuf> {
        std::env::current_exe()
    }

    fn print(&self, channel: Channel, line: &str) -> io::Result<()> {
        match channel {
            Channel::Output => writeln!(io::stdout().lock(), "{line}"),
            Channel::Error => writeln!(io::stderr().lock(), "{line}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc::{self, RecvTimeoutError};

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
    fn work_on_one_share_takes_turns_and_leaves_other_shares_alone() {
        let mac = Mac::new();
        let (started, starts) = mpsc::channel();
        let early = thread::scope(|scope| {
            mac.alone("test:445/one", || {
                scope.spawn(|| mac.alone("test:445/one", || started.send("the same share")));
                let other = mac.alone("test:445/other", || "another share");
                let same = starts.recv_timeout(Duration::from_millis(300));
                (other.expect("a turn"), same)
            })
        });
        assert_eq!(
            early.expect("a turn"),
            ("another share", Err(RecvTimeoutError::Timeout))
        );
        assert_eq!(starts.recv(), Ok("the same share"));
    }

    #[test]
    fn the_mount_table_agrees_with_the_mount_command() {
        let output = Command::new("/sbin/mount").output().expect("mount runs");
        let listing = String::from_utf8_lossy(&output.stdout).into_owned();
        let mounts = Mac::new()
            .mounts()
            .map_err(|problem| problem.to_string())
            .map(|mounts| {
                mounts
                    .iter()
                    .filter(|mount| {
                        let line = format!(
                            "{} on {} ({},",
                            mount.source.display(),
                            mount.point.display(),
                            mount.kind.display()
                        );
                        listing.contains(&line)
                    })
                    .count()
            });
        assert_eq!(mounts, Ok(listing.lines().count()));
    }

    #[test]
    fn a_malformed_url_mounts_nothing() {
        assert_ne!(Mac::new().mount("smb://[", None).get(), 0);
    }

    #[test]
    fn a_refused_connection_keeps_its_status() {
        let status = Mac::new().mount("smb://127.0.0.1:1/absent", None);
        assert_eq!(status.get(), libc::ECONNREFUSED);
    }

    #[test]
    fn the_named_statuses_are_those_of_the_system_headers() {
        use mountkeep_core::macos;

        assert_eq!(macos::EPERM, libc::EPERM);
        assert_eq!(macos::ENOENT, libc::ENOENT);
        assert_eq!(macos::EIO, libc::EIO);
        assert_eq!(macos::EACCES, libc::EACCES);
        assert_eq!(macos::EEXIST, libc::EEXIST);
        assert_eq!(macos::EAUTH, libc::EAUTH);
        assert_eq!(macos::ENEEDAUTH, libc::ENEEDAUTH);
    }

    #[test]
    fn launchctl_reports_an_unknown_service() {
        let service = "gui/0/dev.mountkeep.absent";
        let reply = Mac::new().launchctl(&["print".as_ref(), service.as_ref()]);
        assert!(reply.is_ok_and(|reply| !reply.succeeded && !reply.message.is_empty()));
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
