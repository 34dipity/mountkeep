use std::num::ParseIntError;
use std::path::{Path, PathBuf, absolute};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use mountkeep_core::{Verdict, ensure, observe};

use crate::agent::{Agent, State};
use crate::config::{self, Share};
use crate::keeper::{Keeper, Wait};
use crate::system::{Channel, System, channel_of};
use crate::table::Mount;

const FOREVER: &str = "forever";
const CONFIGURATION_HELP: &str = r#"Configuration:
  [[share]]
  name = "photos"
  url = "smb://nas/photos"
  mount_point = "/Users/me/photos"  # optional; the default is /Volumes/<share>

Passwords come from the Keychain, where Finder saves them."#;

/// Mounts the network shares a Mac should have, at login and on demand.
#[derive(Debug, Parser)]
#[command(name = "mountkeep", version, after_help = CONFIGURATION_HELP)]
pub struct Arguments {
    /// The file that lists the shares [default: ~/.config/mountkeep/config.toml]
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Report where each share is, and fail unless every one is mounted in place
    Status {
        /// The shares to report [default: all]
        names: Vec<String>,
    },
    /// Mount the shares that are missing, without ever opening a dialog
    Mount {
        /// The shares to mount [default: all]
        names: Vec<String>,
        /// Keep trying while a server is unreachable, for this many seconds or without a limit
        #[arg(
            long,
            value_name = "SECONDS",
            num_args = 0..=1,
            require_equals = true,
            default_missing_value = FOREVER,
            value_parser = patience
        )]
        wait: Option<Limit>,
    },
    /// Manage the LaunchAgent that mounts every share at login
    #[command(subcommand)]
    Agent(AgentAction),
}

#[derive(Debug, Clone, Copy, Subcommand)]
enum AgentAction {
    /// Mount every share now and at each login
    Install,
    /// Stop mounting shares at login, and leave the mounted ones alone
    Uninstall,
    /// Report whether launchd knows the agent
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Limit {
    Seconds(u32),
    Forever,
}

fn patience(text: &str) -> Result<Limit, ParseIntError> {
    if text == FOREVER {
        return Ok(Limit::Forever);
    }
    text.parse().map(Limit::Seconds)
}

/// Whether the Mac is in the state that the command asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Fulfilled,
    Unfulfilled,
}

/// Carries out one command for the user whose home directory is `home`.
pub fn run<S: System>(arguments: Arguments, home: &Path, system: &S) -> Result<Outcome> {
    let config = match arguments.config {
        Some(path) => {
            absolute(&path).with_context(|| format!("can't resolve {}", path.display()))?
        },
        None => home.join(".config").join("mountkeep").join("config.toml"),
    };
    match arguments.action {
        Action::Status { names } => {
            let shares = config::select(config::load(&config)?, &names)?;
            let reports = each(&shares, |share| {
                let mut keeper = Keeper::new(system, share, Wait::Forever);
                let verdict = observe(&mut keeper);
                let line = keeper.describe(&verdict);
                Ok((verdict, line))
            })?;
            for (verdict, line) in &reports {
                system.print(channel_of(verdict), line)?;
            }
            Ok(every_share_is_mounted(
                reports.iter().map(|(verdict, _)| verdict),
            ))
        },
        Action::Mount { names, wait } => {
            let shares = config::select(config::load(&config)?, &names)?;
            let wait = deadline(wait, system.now());
            let verdicts = each(&shares, |share| {
                let mut keeper = Keeper::new(system, share, wait);
                let verdict = ensure(&mut keeper);
                system.print(channel_of(&verdict), &keeper.describe(&verdict))?;
                Ok(verdict)
            })?;
            Ok(every_share_is_mounted(&verdicts))
        },
        Action::Agent(action) => manage(action, &Agent::of_user(system, home)?, &config, system),
    }
}

fn manage<S: System>(
    action: AgentAction,
    agent: &Agent<'_, S>,
    config: &Path,
    system: &S,
) -> Result<Outcome> {
    let list = agent.property_list().display();
    let (line, outcome) = match action {
        AgentAction::Install => {
            config::load(config)?;
            let program = system.program().context("can't find this program's path")?;
            agent.install(&program, config)?;
            let line = format!(
                "installed {list} for {}; it logs to {}",
                program.display(),
                agent.log().display()
            );
            (line, Outcome::Fulfilled)
        },
        AgentAction::Uninstall => {
            agent.uninstall()?;
            (format!("uninstalled {list}"), Outcome::Fulfilled)
        },
        AgentAction::Status => match agent.state()? {
            State::Loaded => (format!("loaded from {list}"), Outcome::Fulfilled),
            State::Unloaded => ("not loaded".to_owned(), Outcome::Unfulfilled),
        },
    };
    system.print(Channel::Output, &line)?;
    Ok(outcome)
}

fn deadline(limit: Option<Limit>, now: Duration) -> Wait {
    match limit {
        Some(Limit::Forever) => Wait::Forever,
        Some(Limit::Seconds(seconds)) => {
            Wait::Until(now.saturating_add(Duration::from_secs(seconds.into())))
        },
        None => Wait::Until(now),
    }
}

fn every_share_is_mounted<'verdict>(
    verdicts: impl IntoIterator<Item = &'verdict Verdict<Mount>>,
) -> Outcome {
    if verdicts
        .into_iter()
        .all(|verdict| *verdict == Verdict::Mounted)
    {
        Outcome::Fulfilled
    } else {
        Outcome::Unfulfilled
    }
}

/// Handles every share on its own thread, so one absent server never delays another share.
fn each<T: Send>(shares: &[Share], handle: impl Fn(&Share) -> Result<T> + Sync) -> Result<Vec<T>> {
    thread::scope(|scope| {
        let workers: Vec<_> = shares
            .iter()
            .map(|share| scope.spawn(|| handle(share)))
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .map_err(|_panic| anyhow!("a share's worker panicked"))?
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use std::iter::once;
    use std::os::unix::fs::MetadataExt;

    use tempfile::TempDir;

    use super::*;
    use crate::system::Channel;
    use crate::tests::fake::Fake;

    const THREE: &str = r#"
        [[share]]
        name = "photos"
        url = "smb://nas/photos"

        [[share]]
        name = "work"
        url = "smb://office/files"

        [[share]]
        name = "music"
        url = "smb://nas/music"
    "#;

    struct Desk {
        system: Fake,
        home: TempDir,
    }

    impl Desk {
        fn new() -> Self {
            Self {
                system: Fake::default(),
                home: tempfile::tempdir().expect("a temporary home"),
            }
        }

        fn configured() -> Self {
            let desk = Self::new();
            let directory = desk.home.path().join(".config/mountkeep");
            std::fs::create_dir_all(&directory).expect("a configuration directory");
            std::fs::write(directory.join("config.toml"), THREE).expect("a configuration");
            desk
        }

        fn run(&self, line: &str) -> String {
            let words = once("mountkeep").chain(line.split_whitespace());
            Arguments::try_parse_from(words)
                .map_err(anyhow::Error::from)
                .and_then(|arguments| run(arguments, self.home.path(), &self.system))
                .map_or_else(
                    |problem| problem.to_string(),
                    |outcome| format!("{outcome:?}"),
                )
        }
    }

    fn out(line: &str) -> (Channel, String) {
        (Channel::Output, line.to_owned())
    }

    fn err(line: &str) -> (Channel, String) {
        (Channel::Error, line.to_owned())
    }

    #[test]
    fn a_status_tells_a_silent_server_from_a_missing_mount() {
        let desk = Desk::configured();
        desk.system.silence("office");
        desk.system.list_mount("//me@nas/music", "/Volumes/music");
        assert_eq!(desk.run("status"), "Unfulfilled");
        assert_eq!(
            desk.system.lines(),
            [
                err("photos: not mounted"),
                err("work: office:445 is unreachable"),
                out("music: mounted at /Volumes/music"),
            ]
        );
    }

    #[test]
    fn a_status_of_mounted_shares_is_fulfilled() {
        let desk = Desk::configured();
        desk.system.list_mount("//me@nas/music", "/Volumes/music");
        desk.system.list_mount("//me@nas/photos", "/Volumes/photos");
        desk.system
            .list_mount("//me@office/files", "/Volumes/files");
        assert_eq!(desk.run("status"), "Fulfilled");
        assert_eq!(
            desk.system.lines(),
            [
                out("photos: mounted at /Volumes/photos"),
                out("work: mounted at /Volumes/files"),
                out("music: mounted at /Volumes/music"),
            ]
        );
    }

    #[test]
    fn a_status_asks_every_server_at_the_same_time() {
        let desk = Desk::configured();
        desk.system.answer_once_all_are_asked(3);
        assert_eq!(desk.run("status"), "Unfulfilled");
        assert_eq!(
            desk.system.lines(),
            [
                err("photos: not mounted"),
                err("work: not mounted"),
                err("music: not mounted"),
            ]
        );
    }

    #[test]
    fn a_mount_is_fulfilled_when_the_share_is_in_place() {
        let desk = Desk::configured();
        desk.system
            .place_next_mount("//me@nas/photos", "/Volumes/photos");
        assert_eq!(desk.run("mount photos"), "Fulfilled");
        assert_eq!(
            desk.system.lines(),
            [out("photos: mounted at /Volumes/photos")]
        );
        assert_eq!(
            desk.system.mount_calls(),
            [("smb://nas/photos".to_owned(), None)]
        );
    }

    #[test]
    fn a_share_that_another_program_mounts_first_is_not_mounted_again() {
        let desk = Desk::configured();
        desk.system
            .lose_next_turn("//me@nas/photos", "/Volumes/photos");
        assert_eq!(desk.run("mount photos"), "Fulfilled");
        assert_eq!(desk.system.mount_calls(), []);
        assert_eq!(desk.system.turns(), ["nas:445/photos"]);
    }

    #[test]
    fn a_finished_mount_is_reported_while_another_share_waits() {
        let desk = Desk::configured();
        desk.system.answer_after_reports(1);
        desk.system.list_mount("//me@nas/photos", "/Volumes/photos");
        desk.system
            .place_next_mount("//me@office/files", "/Volumes/files");
        assert_eq!(desk.run("mount photos work"), "Fulfilled");
        assert_eq!(
            desk.system.lines(),
            [
                out("photos: mounted at /Volumes/photos"),
                out("work: mounted at /Volumes/files"),
            ]
        );
    }

    #[test]
    fn a_mount_without_a_wait_tries_once() {
        let desk = Desk::configured();
        desk.system.refuse_mounts(-6602);
        assert_eq!(desk.run("mount photos"), "Unfulfilled");
        assert_eq!(desk.system.mount_calls().len(), 1);
        assert_eq!(desk.system.sleeps().len(), 0);
    }

    #[test]
    fn a_limited_wait_ends_at_its_deadline() {
        let desk = Desk::configured();
        desk.system.silence("nas");
        desk.system.sleep(Duration::from_secs(5));
        assert_eq!(desk.run("mount photos --wait=10"), "Unfulfilled");
        assert_eq!(
            desk.system.sleeps(),
            [5, 1, 2, 4, 3].map(Duration::from_secs)
        );
        assert_eq!(
            desk.system.lines().last(),
            Some(&err("photos: nas:445 is unreachable"))
        );
    }

    #[test]
    fn a_wait_is_announced_once() {
        let desk = Desk::configured();
        desk.system.silence("nas");
        assert_eq!(desk.run("mount photos --wait=10"), "Unfulfilled");
        assert_eq!(
            desk.system.lines(),
            [
                err("photos: waiting for nas:445"),
                err("photos: nas:445 is unreachable"),
            ]
        );
    }

    #[test]
    fn a_wait_without_a_limit_outlasts_a_late_server() {
        let desk = Desk::configured();
        desk.system.answer_at(Duration::from_hours(24));
        desk.system
            .place_next_mount("//me@nas/photos", "/Volumes/photos");
        assert_eq!(desk.run("mount --wait photos"), "Fulfilled");
        assert!(desk.system.now() >= Duration::from_hours(24));
    }

    #[test]
    fn a_closed_output_stops_no_mount() {
        let desk = Desk::configured();
        desk.system.close_output();
        desk.system.answer_at(Duration::from_secs(5));
        desk.system
            .place_next_mount("//me@nas/photos", "/Volumes/photos");
        assert_eq!(desk.run("mount photos --wait"), "broken pipe");
        assert_eq!(desk.system.mount_calls().len(), 1);
    }

    #[test]
    fn a_limit_is_a_whole_number_of_seconds() {
        let desk = Desk::configured();
        for limit in ["-1", "1.5", "soon", ""] {
            let problem = desk.run(&format!("mount --wait={limit}"));
            assert!(
                problem.starts_with(&format!("error: invalid value '{limit}' for '--wait")),
                "{problem}"
            );
        }
    }

    #[test]
    fn names_select_shares_in_the_order_of_the_file() {
        let desk = Desk::configured();
        assert_eq!(desk.run("status music photos"), "Unfulfilled");
        assert_eq!(
            desk.system.lines(),
            [err("photos: not mounted"), err("music: not mounted")]
        );
        assert_eq!(desk.run("status music typo"), "no share is named `typo`");
        assert_eq!(desk.system.lines().len(), 2);
    }

    #[test]
    fn an_agent_status_tells_whether_launchd_knows_the_agent() {
        let desk = Desk::configured();
        assert_eq!(desk.run("agent status"), "Unfulfilled");
        desk.system.load_agent(0);
        assert_eq!(desk.run("agent status"), "Fulfilled");
        let list = desk
            .home
            .path()
            .join("Library/LaunchAgents/dev.mountkeep.login.plist");
        assert_eq!(
            desk.system.lines(),
            [
                out("not loaded"),
                out(&format!("loaded from {}", list.display())),
            ]
        );
        let home = std::fs::metadata(desk.home.path()).expect("a home");
        let user = home.uid();
        let service = PathBuf::from(format!("gui/{user}/dev.mountkeep.login"));
        assert_eq!(
            desk.system.launchctl_calls(),
            [
                vec!["print".into(), service.clone()],
                vec!["print".into(), service]
            ]
        );
    }

    #[test]
    fn an_agent_install_writes_its_property_list() {
        let desk = Desk::configured();
        assert_eq!(desk.run("agent install"), "Fulfilled");
        let library = desk.home.path().join("Library");
        let list = library.join("LaunchAgents/dev.mountkeep.login.plist");
        assert_eq!(
            desk.system.lines(),
            [out(&format!(
                "installed {} for /opt/a&b/mountkeep; it logs to {}",
                list.display(),
                library.join("Logs/mountkeep.log").display()
            ))]
        );
        let document = std::fs::read_to_string(&list).expect("a property list");
        assert!(document.contains("/.config/mountkeep/config.toml</string>"));
    }

    #[test]
    fn an_agent_uninstall_stops_the_agent_and_removes_its_property_list() {
        let desk = Desk::configured();
        assert_eq!(desk.run("agent install"), "Fulfilled");
        assert_eq!(desk.run("agent uninstall"), "Fulfilled");
        let list = desk
            .home
            .path()
            .join("Library/LaunchAgents/dev.mountkeep.login.plist");
        assert_eq!(
            desk.system.lines().last(),
            Some(&out(&format!("uninstalled {}", list.display())))
        );
        assert!(!desk.system.agent_is_loaded());
        assert!(!list.exists());
    }

    #[test]
    fn an_agent_needs_a_readable_configuration() {
        let desk = Desk::configured();
        assert_eq!(
            desk.run("agent install --config /nonexistent/config.toml"),
            "can't read /nonexistent/config.toml"
        );
        assert!(!desk.system.agent_is_loaded());
    }

    #[test]
    fn a_relative_configuration_path_becomes_absolute() {
        let directory = std::env::current_dir().expect("a current directory");
        assert_eq!(
            Desk::new().run("agent install --config missing.toml"),
            format!("can't read {}/missing.toml", directory.display())
        );
    }

    #[test]
    fn the_help_shows_a_configuration_that_works() {
        let help = Desk::new().run("--help");
        let example: Vec<_> = help
            .lines()
            .skip_while(|line| *line != "Configuration:")
            .skip(1)
            .take_while(|line| !line.is_empty())
            .collect();
        let places = config::interpret(Path::new("help"), &example.join("\n"))
            .map(|shares| {
                shares
                    .iter()
                    .map(|share| share.mount_point.path().to_owned())
                    .collect()
            })
            .map_err(|problem| problem.to_string());
        assert_eq!(places, Ok(vec![PathBuf::from("/Users/me/photos")]));
    }

    #[test]
    fn a_missing_configuration_is_reported() {
        let desk = Desk::new();
        assert_eq!(
            desk.run("status --config /nonexistent/config.toml"),
            "can't read /nonexistent/config.toml"
        );
        assert_eq!(
            desk.run("status"),
            format!(
                "can't read {}/.config/mountkeep/config.toml",
                desk.home.path().display()
            )
        );
    }
}
