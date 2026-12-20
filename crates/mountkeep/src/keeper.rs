use std::time::Duration;

use mountkeep_core::{Failure, Located, Patience, Pause, Port, Reach, Refusal, Status, Verdict};

use crate::config::Share;
use crate::system::{Channel, System};
use crate::table::{self, Mount};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    Until(Duration),
    Forever,
}

/// Connects the mount decision for one share to the system.
#[derive(Debug)]
pub(crate) struct Keeper<'run, S> {
    system: &'run S,
    share: &'run Share,
    wait: Wait,
    announced: bool,
}

impl<'run, S: System> Keeper<'run, S> {
    pub(crate) const fn new(system: &'run S, share: &'run Share, wait: Wait) -> Self {
        Self {
            system,
            share,
            wait,
            announced: false,
        }
    }

    pub(crate) fn describe(&self, verdict: &Verdict<Mount>) -> String {
        let expected = self.share.mount_point.path().display();
        let address = &self.share.address;
        let reason = match verdict {
            Verdict::Mounted => format!("mounted at {expected}"),
            Verdict::Failed(Failure::Unreachable) => {
                format!("{}:{} is unreachable", address.host(), address.port())
            },
            Verdict::Elsewhere(_) | Verdict::Occupied(_) | Verdict::Failed(_) => {
                "not mounted".to_owned()
            },
        };
        format!("{}: {reason}", self.share.name)
    }

    fn announce(&mut self) {
        if self.announced {
            return;
        }
        self.announced = true;
        let address = &self.share.address;
        let line = format!(
            "{}: waiting for {}:{}",
            self.share.name,
            address.host(),
            address.port()
        );
        let _announced = self.system.print(Channel::Error, &line);
    }
}

impl<S: System> Port for Keeper<'_, S> {
    type Mount = Mount;

    fn locate(&mut self) -> Result<Located<Mount>, Status> {
        let mounts = self
            .system
            .mounts()
            .map_err(|error| Status::new(error.raw_os_error().unwrap_or_default()))?;
        let expected = self.share.mount_point.path();
        Ok(table::find(&self.share.address, expected, mounts))
    }

    fn reach(&mut self) -> Reach {
        let address = &self.share.address;
        if self.system.answers(address.host(), address.port()) {
            Reach::Reachable
        } else {
            Reach::Unreachable
        }
    }

    fn mount(&mut self) -> Result<(), Refusal> {
        self.system.mount(self.share.address.url(), None).outcome()
    }

    fn wait(&mut self, pause: Pause) -> Patience {
        let pause = Duration::from_secs(pause.seconds().into());
        let pause = match self.wait {
            Wait::Forever => pause,
            Wait::Until(deadline) => pause.min(deadline.saturating_sub(self.system.now())),
        };
        if pause.is_zero() {
            return Patience::Spent;
        }
        self.announce();
        self.system.sleep(pause);
        Patience::Remains
    }
}
