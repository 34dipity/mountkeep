use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use mountkeep_core::Status;

use crate::system::{Channel, Reply, System};
use crate::table::Mount;

const PORT: u16 = 445;
const PROGRAM: &str = "/opt/a&b/mountkeep";
/// Longer than any wait a test asks for, so an endless one fails instead of hanging.
const HORIZON: Duration = Duration::from_hours(48);
/// How long a server waits for another thread, so a missing one fails instead of hanging.
const PATIENCE: Duration = Duration::from_secs(10);

/// A Mac in memory, where sleeping moves the clock.
#[derive(Debug, Default)]
pub(crate) struct Fake {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    now: Duration,
    sleeps: Vec<Duration>,
    table: Vec<Mount>,
    placements: Vec<Mount>,
    status: i32,
    mount_calls: Vec<(String, Option<PathBuf>)>,
    silent: Vec<String>,
    answers_at: Duration,
    asked: Vec<String>,
    gathering: usize,
    reports: usize,
    lines: Vec<(Channel, String)>,
    output_closed: bool,
}

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("no poisoned state")
    }

    pub(crate) fn list_mount(&self, source: &str, point: &str) {
        self.state().table.push(smb(source, point));
    }

    pub(crate) fn place_next_mount(&self, source: &str, point: &str) {
        self.state().placements.push(smb(source, point));
    }

    pub(crate) fn sleeps(&self) -> Vec<Duration> {
        self.state().sleeps.clone()
    }

    pub(crate) fn refuse_mounts(&self, status: i32) {
        self.state().status = status;
    }

    pub(crate) fn mount_calls(&self) -> Vec<(String, Option<PathBuf>)> {
        self.state().mount_calls.clone()
    }

    pub(crate) fn silence(&self, host: &str) {
        self.state().silent.push(host.to_owned());
    }

    pub(crate) fn answer_once_all_are_asked(&self, servers: usize) {
        self.state().gathering = servers;
    }

    pub(crate) fn answer_after_reports(&self, lines: usize) {
        self.state().reports = lines;
    }

    pub(crate) fn answer_at(&self, moment: Duration) {
        self.state().answers_at = moment;
    }

    pub(crate) fn close_output(&self) {
        self.state().output_closed = true;
    }

    pub(crate) fn lines(&self) -> Vec<(Channel, String)> {
        self.state().lines.clone()
    }
}

fn smb(source: &str, point: &str) -> Mount {
    Mount {
        kind: "smbfs".into(),
        source: source.into(),
        point: point.into(),
    }
}

impl System for Fake {
    fn mounts(&self) -> io::Result<Vec<Mount>> {
        Ok(self.state().table.clone())
    }

    fn answers(&self, host: &str, port: u16) -> bool {
        assert_eq!(port, PORT);
        self.state().asked.push(host.to_owned());
        self.changed.notify_all();
        let (state, waited) = self
            .changed
            .wait_timeout_while(self.state(), PATIENCE, |state| {
                state.asked.len() < state.gathering || state.lines.len() < state.reports
            })
            .expect("no poisoned state");
        let silent = waited.timed_out()
            || state.now < state.answers_at
            || state.silent.iter().any(|silent| silent == host);
        drop(state);
        !silent
    }

    fn mount(&self, url: &str, directory: Option<&Path>) -> Status {
        let mut state = self.state();
        state
            .mount_calls
            .push((url.to_owned(), directory.map(Path::to_owned)));
        if state.status == 0 && !state.placements.is_empty() {
            let mount = state.placements.remove(0);
            state.table.push(mount);
        }
        Status::new(state.status)
    }

    fn now(&self) -> Duration {
        self.state().now
    }

    fn sleep(&self, duration: Duration) {
        let mut state = self.state();
        state.now = state.now.saturating_add(duration);
        state.sleeps.push(duration);
        let endless = state.now >= HORIZON;
        drop(state);
        assert!(!endless, "the program sleeps without end");
    }

    fn launchctl(&self, _arguments: &[&Path]) -> io::Result<Reply> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn program(&self) -> io::Result<PathBuf> {
        Ok(PROGRAM.into())
    }

    fn print(&self, channel: Channel, line: &str) -> io::Result<()> {
        let mut state = self.state();
        if state.output_closed {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        state.lines.push((channel, line.to_owned()));
        drop(state);
        self.changed.notify_all();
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

#[test]
fn mounts_and_lines_keep_their_order() {
    let system = Fake::default();
    for point in ["/Volumes/b", "/Volumes/a"] {
        system.list_mount("//nas/home", point);
        system
            .print(Channel::Output, point)
            .expect("an open output");
    }
    let mounts = system.mounts().expect("a mount table");
    let points: Vec<_> = mounts.iter().map(|mount| mount.point.as_path()).collect();
    assert_eq!(points, [Path::new("/Volumes/b"), Path::new("/Volumes/a")]);
    assert_eq!(
        system.lines(),
        ["/Volumes/b", "/Volumes/a"].map(|line| (Channel::Output, line.to_owned()))
    );
}
