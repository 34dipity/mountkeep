use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::system::System;

const LABEL: &str = "dev.mountkeep.login";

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
    service: PathBuf,
}

impl<'run, S: System> Agent<'run, S> {
    pub(crate) fn of_user(system: &'run S, home: &Path) -> Result<Self> {
        let user = fs::metadata(home)
            .with_context(|| format!("can't inspect {}", home.display()))?
            .uid();
        Ok(Self {
            system,
            property_list: home
                .join("Library")
                .join("LaunchAgents")
                .join(format!("{LABEL}.plist")),
            service: PathBuf::from(format!("gui/{user}")).join(LABEL),
        })
    }

    pub(crate) fn property_list(&self) -> &Path {
        &self.property_list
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
