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

/// A Mac in memory, where sleeping moves the clock and launchd needs a while to unload an agent.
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
    rivals: Vec<Mount>,
    turns: Vec<String>,
    refuses_turns: bool,
    status: i32,
    mount_calls: Vec<(String, Option<PathBuf>)>,
    silent: Vec<String>,
    answers_at: Duration,
    asked: Vec<String>,
    gathering: usize,
    reports: usize,
    lines: Vec<(Channel, String)>,
    output_closed: bool,
    launchd: Launchd,
}

#[derive(Debug, Default)]
struct Launchd {
    loaded: bool,
    checks_until_unloaded: Option<usize>,
    unload_checks: usize,
    refuses_bootstrap: bool,
    refuses_bootout: bool,
    calls: Vec<Vec<PathBuf>>,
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

    /// Lets another program finish its mount before the next turn.
    pub(crate) fn lose_next_turn(&self, source: &str, point: &str) {
        self.state().rivals.push(smb(source, point));
    }

    pub(crate) fn refuse_turns(&self) {
        self.state().refuses_turns = true;
    }

    pub(crate) fn turns(&self) -> Vec<String> {
        self.state().turns.clone()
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

    pub(crate) fn load_agent(&self, unload_checks: usize) {
        let launchd = &mut self.state().launchd;
        launchd.loaded = true;
        launchd.unload_checks = unload_checks;
    }

    pub(crate) fn refuse_bootstrap(&self) {
        self.state().launchd.refuses_bootstrap = true;
    }

    pub(crate) fn refuse_bootout(&self) {
        self.state().launchd.refuses_bootout = true;
    }

    pub(crate) fn agent_is_loaded(&self) -> bool {
        self.state().launchd.loaded
    }

    pub(crate) fn launchctl_calls(&self) -> Vec<Vec<PathBuf>> {
        self.state().launchd.calls.clone()
    }
}

fn smb(source: &str, point: &str) -> Mount {
    Mount {
        kind: "smbfs".into(),
        source: source.into(),
        point: point.into(),
    }
}

impl Launchd {
    fn answer(&mut self, verb: &str) -> Reply {
        match verb {
            "print" => {
                self.checks_until_unloaded = match self.checks_until_unloaded {
                    Some(0) => {
                        self.loaded = false;
                        None
                    },
                    checks => checks.map(|left| left.saturating_sub(1)),
                };
                reply(self.loaded, "Could not find service")
            },
            "bootout" if self.refuses_bootout => reply(false, "Boot-out failed"),
            "bootout" => {
                self.checks_until_unloaded = Some(self.unload_checks);
                reply(true, "")
            },
            "bootstrap" if self.refuses_bootstrap || self.loaded => {
                reply(false, "Bootstrap failed")
            },
            "bootstrap" => {
                self.loaded = true;
                reply(true, "")
            },
            _ => reply(false, "Unrecognized subcommand"),
        }
    }
}

fn reply(succeeded: bool, message: &str) -> Reply {
    Reply {
        succeeded,
        message: message.to_owned(),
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

    fn alone<T>(&self, share: &str, work: impl FnOnce() -> T) -> io::Result<T> {
        let mut state = self.state();
        if state.refuses_turns {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        state.turns.push(share.to_owned());
        let mut finished = std::mem::take(&mut state.rivals);
        state.table.append(&mut finished);
        drop(state);
        Ok(work())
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

    fn launchctl(&self, arguments: &[&Path]) -> io::Result<Reply> {
        let launchd = &mut self.state().launchd;
        launchd
            .calls
            .push(arguments.iter().map(|part| (*part).to_owned()).collect());
        let verb = arguments.first().and_then(|verb| verb.to_str());
        Ok(launchd.answer(verb.expect("a launchctl verb")))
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
fn launchd_drops_an_agent_a_while_after_its_bootout() {
    let system = Fake::default();
    system.load_agent(1);
    for (verb, succeeds, loaded) in [
        ("bootstrap", false, true),
        ("bootout", true, true),
        ("print", true, true),
        ("print", false, false),
        ("bootstrap", true, true),
    ] {
        let reply = system.launchctl(&[Path::new(verb)]).expect("a reply");
        assert_eq!(
            (reply.succeeded, system.agent_is_loaded()),
            (succeeds, loaded)
        );
    }
    assert_eq!(system.launchctl_calls().len(), 5);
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
