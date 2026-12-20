use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::system::{Reply, System};

const LABEL: &str = "dev.mountkeep.login";
const PROLOG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">"#;
/// launchd finishes a bootout after the command returns, and a bootstrap before then fails.
const UNLOAD_CHECKS: usize = 50;
const UNLOAD_CHECK_PAUSE: Duration = Duration::from_millis(100);
/// XML 1.0 has no way to write these two characters, or any control character but the tab and line ends.
const OUTSIDE_XML: [char; 2] = ['\u{fffe}', '\u{ffff}'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Loaded,
    Unloaded,
}

/// The LaunchAgent that mounts every share at login.
#[derive(Debug)]
pub(crate) struct Agent<'run, S> {
    system: &'run S,
    property_list: PathBuf,
    log: PathBuf,
    domain: PathBuf,
    service: PathBuf,
}

impl<'run, S: System> Agent<'run, S> {
    pub(crate) fn of_user(system: &'run S, home: &Path) -> Result<Self> {
        let user = fs::metadata(home)
            .with_context(|| format!("can't inspect {}", home.display()))?
            .uid();
        let domain = PathBuf::from(format!("gui/{user}"));
        let library = home.join("Library");
        Ok(Self {
            system,
            property_list: library.join("LaunchAgents").join(format!("{LABEL}.plist")),
            log: library.join("Logs").join("mountkeep.log"),
            service: domain.join(LABEL),
            domain,
        })
    }

    pub(crate) fn property_list(&self) -> &Path {
        &self.property_list
    }

    pub(crate) fn log(&self) -> &Path {
        &self.log
    }

    pub(crate) fn install(&self, program: &Path, config: &Path) -> Result<()> {
        let document = render(program, config, &self.log)?;
        for path in [&self.property_list, &self.log] {
            if let Some(directory) = path.parent() {
                fs::create_dir_all(directory)
                    .with_context(|| format!("can't create {}", directory.display()))?;
            }
        }
        self.unload()?;
        fs::write(&self.property_list, document)
            .with_context(|| format!("can't write {}", self.property_list.display()))?;
        let reply = self.launchctl(&["bootstrap".as_ref(), &self.domain, &self.property_list])?;
        succeeded(&reply, "bootstrap")
    }

    pub(crate) fn uninstall(&self) -> Result<()> {
        self.unload()?;
        match fs::remove_file(&self.property_list) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => {
                Err(error).with_context(|| format!("can't remove {}", self.property_list.display()))
            },
        }
    }

    pub(crate) fn state(&self) -> Result<State> {
        let reply = self.launchctl(&["print".as_ref(), &self.service])?;
        Ok(if reply.succeeded {
            State::Loaded
        } else {
            State::Unloaded
        })
    }

    fn unload(&self) -> Result<()> {
        if self.state()? == State::Unloaded {
            return Ok(());
        }
        let reply = self.launchctl(&["bootout".as_ref(), &self.service])?;
        for _ in 0..UNLOAD_CHECKS {
            if self.state()? == State::Unloaded {
                return Ok(());
            }
            self.system.sleep(UNLOAD_CHECK_PAUSE);
        }
        succeeded(&reply, "bootout")?;
        bail!("launchd still runs {LABEL}")
    }

    fn launchctl(&self, arguments: &[&Path]) -> Result<Reply> {
        self.system
            .launchctl(arguments)
            .context("can't run launchctl")
    }
}

fn succeeded(reply: &Reply, operation: &str) -> Result<()> {
    if reply.succeeded {
        return Ok(());
    }
    bail!("launchctl {operation} failed: {}", reply.message.trim())
}

fn render(program: &Path, config: &Path, log: &Path) -> Result<String> {
    let (program, config, log) = (escaped(program)?, escaped(config)?, escaped(log)?);
    Ok(format!(
        r#"{PROLOG}
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{program}</string>
		<string>--config</string>
		<string>{config}</string>
		<string>mount</string>
		<string>--wait</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>StandardOutPath</key>
	<string>{log}</string>
	<key>StandardErrorPath</key>
	<string>{log}</string>
</dict>
</plist>
"#
    ))
}

fn escaped(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .with_context(|| format!("{} isn't UTF-8", path.display()))?;
    if text.contains(char::is_control) || text.contains(OUTSIDE_XML) {
        bail!("a property list can't hold the path {text:?}");
    }
    Ok(text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;"))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    use proptest::prelude::*;
    use tempfile::TempDir;

    use super::*;
    use crate::tests::fake::Fake;

    const PROGRAM: &str = "/Users/a&b/bin/mountkeep";
    const CONFIG: &str = "/Users/a&b/<config>.toml";

    fn home() -> TempDir {
        tempfile::tempdir().expect("a temporary home")
    }

    fn agent<'run>(system: &'run Fake, home: &TempDir) -> Agent<'run, Fake> {
        Agent::of_user(system, home.path()).expect("an agent of the user")
    }

    #[test]
    fn an_installed_agent_is_started_from_its_property_list() {
        let (system, home) = (Fake::default(), home());
        let agent = agent(&system, &home);
        agent
            .install(PROGRAM.as_ref(), CONFIG.as_ref())
            .expect("an installed agent");
        let user = fs::metadata(home.path()).expect("a home").uid();
        assert_eq!(
            system.launchctl_calls().last(),
            Some(&vec![
                "bootstrap".into(),
                format!("gui/{user}").into(),
                agent.property_list().to_owned(),
            ])
        );
        assert_eq!(agent.state().expect("a state"), State::Loaded);
    }

    #[test]
    fn an_installed_agent_finds_the_directory_of_its_log() {
        let (system, home) = (Fake::default(), home());
        let agent = agent(&system, &home);
        agent
            .install(PROGRAM.as_ref(), CONFIG.as_ref())
            .expect("an installed agent");
        assert!(agent.log().parent().is_some_and(Path::is_dir));
    }

    #[test]
    fn a_path_with_markup_is_escaped() {
        let (system, home) = (Fake::default(), home());
        let agent = agent(&system, &home);
        agent
            .install(PROGRAM.as_ref(), CONFIG.as_ref())
            .expect("an installed agent");
        let document = fs::read_to_string(agent.property_list()).expect("a property list");
        assert!(document.contains("<string>/Users/a&amp;b/bin/mountkeep</string>"));
        assert!(document.contains("<string>/Users/a&amp;b/&lt;config&gt;.toml</string>"));
    }

    #[test]
    fn a_path_outside_the_property_list_format_changes_nothing() {
        for (name, message) in [
            (
                &b"line\nbreak"[..],
                r#"a property list can't hold the path "/line\nbreak""#,
            ),
            (b"nul\0", r#"a property list can't hold the path "/nul\0""#),
            (
                "\u{fffe}".as_bytes(),
                r#"a property list can't hold the path "/\u{fffe}""#,
            ),
            (
                "\u{ffff}".as_bytes(),
                r#"a property list can't hold the path "/\u{ffff}""#,
            ),
            (b"\xff", "/\u{fffd} isn't UTF-8"),
        ] {
            let (system, home) = (Fake::default(), home());
            let config = Path::new("/").join(OsStr::from_bytes(name));
            assert_eq!(
                agent(&system, &home)
                    .install(PROGRAM.as_ref(), &config)
                    .map_err(|problem| problem.to_string()),
                Err(message.to_owned())
            );
            assert!(!home.path().join("Library").exists());
            assert_eq!(system.launchctl_calls().len(), 0);
        }
    }

    fn install(agent: &Agent<'_, Fake>) -> Result<(), String> {
        agent
            .install(PROGRAM.as_ref(), CONFIG.as_ref())
            .map_err(|problem| problem.to_string())
    }

    #[test]
    fn a_reinstallation_waits_until_launchd_drops_the_older_agent() {
        let (system, home) = (Fake::default(), home());
        system.load_agent(3);
        assert_eq!(install(&agent(&system, &home)), Ok(()));
        assert_eq!(system.sleeps(), [Duration::from_millis(100); 3]);
        assert!(system.agent_is_loaded());
    }

    #[test]
    fn an_agent_that_stays_loaded_keeps_its_property_list() {
        let (system, home) = (Fake::default(), home());
        let agent = agent(&system, &home);
        fs::create_dir_all(home.path().join("Library/LaunchAgents")).expect("a directory");
        fs::write(agent.property_list(), "older").expect("an older property list");
        system.load_agent(usize::MAX);
        assert_eq!(
            install(&agent),
            Err("launchd still runs dev.mountkeep.login".to_owned())
        );
        let document = fs::read_to_string(agent.property_list()).expect("a property list");
        assert_eq!(document, "older");
    }

    #[test]
    fn a_refused_stop_keeps_the_reason_of_launchd() {
        let (system, home) = (Fake::default(), home());
        system.load_agent(0);
        system.refuse_bootout();
        assert_eq!(
            install(&agent(&system, &home)),
            Err("launchctl bootout failed: Boot-out failed".to_owned())
        );
    }

    fn uninstall(agent: &Agent<'_, Fake>) -> Result<(), String> {
        agent.uninstall().map_err(|problem| problem.to_string())
    }

    #[test]
    fn an_absent_agent_is_already_uninstalled() {
        let (system, home) = (Fake::default(), home());
        assert_eq!(uninstall(&agent(&system, &home)), Ok(()));
    }

    #[test]
    fn a_property_list_that_stays_in_place_is_an_error() {
        let (system, home) = (Fake::default(), home());
        let agent = agent(&system, &home);
        fs::create_dir_all(agent.property_list()).expect("a directory in its place");
        assert_eq!(
            uninstall(&agent),
            Err(format!("can't remove {}", agent.property_list().display()))
        );
    }

    #[test]
    fn an_escaped_path_holds_no_markup_and_reads_back() {
        proptest!(|(text in "[^\\p{C}]*")| {
            let written = escaped(Path::new(&text)).expect("a printable path");
            prop_assert!(!written.contains(['<', '>']));
            let read = written
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&");
            prop_assert_eq!(read, text);
        });
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_reads_every_value_of_the_property_list_back() {
        let (system, home) = (Fake::default(), home());
        let agent = agent(&system, &home);
        assert_eq!(install(&agent), Ok(()));
        let log = agent.log().to_str().expect("a text path");
        for (key, format, value) in [
            ("Label", "raw", "dev.mountkeep.login"),
            (
                "ProgramArguments",
                "json",
                r#"["/Users/a&b/bin/mountkeep","--config","/Users/a&b/<config>.toml","mount","--wait"]"#,
            ),
            ("RunAtLoad", "raw", "true"),
            ("LimitLoadToSessionType", "raw", "Aqua"),
            ("StandardOutPath", "raw", log),
            ("StandardErrorPath", "raw", log),
        ] {
            let output = std::process::Command::new("/usr/bin/plutil")
                .args(["-extract", key, format, "-n", "-o", "-"])
                .arg(agent.property_list())
                .output()
                .expect("plutil runs");
            let text = String::from_utf8_lossy(&output.stdout).replace("\\/", "/");
            assert_eq!(text, value);
        }
    }

    #[test]
    fn a_refused_start_keeps_the_reason_of_launchd() {
        let (system, home) = (Fake::default(), home());
        system.refuse_bootstrap();
        assert_eq!(
            agent(&system, &home)
                .install(PROGRAM.as_ref(), CONFIG.as_ref())
                .map_err(|problem| problem.to_string()),
            Err("launchctl bootstrap failed: Bootstrap failed".to_owned())
        );
    }
}
