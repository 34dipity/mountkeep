use std::fs;
use std::io;
use std::time::Duration;

use mountkeep_core::{Failure, Located, Patience, Pause, Port, Reach, Refusal, Status, Verdict};

use crate::config::{MountPoint, Share};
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
        let mounts = self.system.mounts().map_err(|error| status(&error))?;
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
        let directory = match &self.share.mount_point {
            MountPoint::SystemDefault(_) => None,
            MountPoint::Chosen(path) => {
                fs::create_dir_all(path).map_err(|error| Refusal::Unexplained(status(&error)))?;
                Some(path.as_path())
            },
        };
        self.system
            .mount(self.share.address.url(), directory)
            .outcome()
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

fn status(error: &io::Error) -> Status {
    Status::new(error.raw_os_error().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use mountkeep_core::ensure;

    use super::*;
    use crate::address::Address;
    use crate::config::MountPoint;
    use crate::tests::fake::Fake;

    const URL: &str = "smb://nas/home";
    const ONCE: Wait = Wait::Until(Duration::ZERO);

    fn share(mount_point: MountPoint) -> Share {
        Share {
            name: "photos".to_owned(),
            address: Address::from_url(URL).expect("a valid address"),
            mount_point,
        }
    }

    #[test]
    fn a_chosen_directory_is_created_before_the_mount() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let root = root.path().canonicalize().expect("a real path");
        let chosen = root.join("new").join("photos");
        let system = Fake::default();
        system.place_next_mount("//someone@nas/home", chosen.to_str().expect("a text path"));
        let share = share(MountPoint::Chosen(chosen.clone()));
        let verdict = ensure(&mut Keeper::new(&system, &share, ONCE));
        assert_eq!(verdict, Verdict::Mounted);
        assert!(chosen.is_dir());
        assert_eq!(system.mount_calls(), [(URL.to_owned(), Some(chosen))]);
    }
}
