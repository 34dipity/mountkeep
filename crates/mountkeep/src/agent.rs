use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::system::System;

const LABEL: &str = "dev.mountkeep.login";
const PROLOG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">"#;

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
    service: PathBuf,
}

impl<'run, S: System> Agent<'run, S> {
    pub(crate) fn of_user(system: &'run S, home: &Path) -> Result<Self> {
        let user = fs::metadata(home)
            .with_context(|| format!("can't inspect {}", home.display()))?
            .uid();
        let library = home.join("Library");
        Ok(Self {
            system,
            property_list: library.join("LaunchAgents").join(format!("{LABEL}.plist")),
            log: library.join("Logs").join("mountkeep.log"),
            service: PathBuf::from(format!("gui/{user}")).join(LABEL),
        })
    }

    pub(crate) fn property_list(&self) -> &Path {
        &self.property_list
    }

    pub(crate) fn log(&self) -> &Path {
        &self.log
    }

    pub(crate) fn install(&self, program: &Path, config: &Path) -> Result<()> {
        if let Some(directory) = self.property_list.parent() {
            fs::create_dir_all(directory)
                .with_context(|| format!("can't create {}", directory.display()))?;
        }
        fs::write(&self.property_list, render(program, config, &self.log))
            .with_context(|| format!("can't write {}", self.property_list.display()))
    }

    pub(crate) fn state(&self) -> Result<State> {
        let reply = self
            .system
            .launchctl(&["print".as_ref(), &self.service])
            .context("can't run launchctl")?;
        Ok(if reply.succeeded {
            State::Loaded
        } else {
            State::Unloaded
        })
    }
}

fn render(program: &Path, config: &Path, log: &Path) -> String {
    let (program, config, log) = (program.display(), config.display(), log.display());
    format!(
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
    )
}
