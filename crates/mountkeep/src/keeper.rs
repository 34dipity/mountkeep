use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mountkeep_core::{
    Failure, Located, Patience, Pause, Port, Reach, Refusal, Status, Verdict, macos,
};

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
    expected: PathBuf,
    wait: Wait,
    announced: bool,
}

impl<'run, S: System> Keeper<'run, S> {
    pub(crate) fn new(system: &'run S, share: &'run Share, wait: Wait) -> Self {
        Self {
            system,
            share,
            expected: expected(&share.mount_point),
            wait,
            announced: false,
        }
    }

    pub(crate) fn describe(&self, verdict: &Verdict<Mount>) -> String {
        let expected = self.expected.display();
        let address = &self.share.address;
        let reason = match verdict {
            Verdict::Mounted => format!("mounted at {expected}"),
            Verdict::Failed(Failure::Unreachable) => {
                format!("{}:{} is unreachable", address.host(), address.port())
            },
            Verdict::Occupied(Mount { source, .. }) => {
                format!("{expected} is taken by {}", source.display())
            },
            Verdict::Elsewhere(Mount { point, .. }) => {
                format!("mounted at {} instead of {expected}", point.display())
            },
            Verdict::Failed(Failure::Refused(Refusal::Credentials)) => format!(
                "{} refused the saved password; connect once in Finder and save it in the Keychain",
                address.host()
            ),
            Verdict::Failed(Failure::Refused(Refusal::MissingShare)) => {
                format!("{} has no share named {}", address.host(), address.share())
            },
            Verdict::Failed(Failure::Refused(Refusal::Unexplained(status))) => format!(
                "{} answers, but the mount failed: {}",
                address.host(),
                meaning(*status)
            ),
            Verdict::Failed(Failure::Unlocated(status)) => {
                format!("can't read the mount table: {}", meaning(*status))
            },
            Verdict::Failed(Failure::NotMounted) => "not mounted".to_owned(),
        };
        format!("{}: {reason}", self.share.name)
    }

    fn look(&self) -> Result<Located<Mount>, Status> {
        let mounts = self.system.mounts().map_err(|error| status(&error))?;
        Ok(table::find(&self.share.address, &self.expected, mounts))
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
        self.look()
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
                self.expected = resolved(path);
                Some(self.expected.as_path())
            },
        };
        let address = &self.share.address;
        let turn = format!("{}:{}/{}", address.host(), address.port(), address.share())
            .to_ascii_lowercase();
        self.system
            .alone(&turn, || match self.look() {
                Ok(Located::Absent) => self.system.mount(address.url(), directory).outcome(),
                Ok(Located::Expected | Located::Elsewhere(_) | Located::Occupied(_)) => Ok(()),
                Err(status) => Err(Refusal::Unexplained(status)),
            })
            .map_err(|error| Refusal::Unexplained(status(&error)))?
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

fn expected(mount_point: &MountPoint) -> PathBuf {
    match mount_point {
        MountPoint::SystemDefault(path) => path.clone(),
        MountPoint::Chosen(path) => resolved(path),
    }
}

/// The path as the mount table spells it, resolved without touching the mounted share itself.
fn resolved(path: &Path) -> PathBuf {
    match (path.parent().map(Path::canonicalize), path.file_name()) {
        (Some(Ok(parent)), Some(name)) => parent.join(name),
        (Some(Err(_)) | None, _) | (_, None) => path.to_owned(),
    }
}

fn status(error: &io::Error) -> Status {
    Status::new(error.raw_os_error().unwrap_or(macos::EIO))
}

fn meaning(status: Status) -> String {
    let code = status.get();
    if code.is_positive() {
        io::Error::from_raw_os_error(code).to_string()
    } else {
        format!("macOS returned the status {code}")
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use mountkeep_core::{ensure, observe};

    use super::*;
    use crate::address::Address;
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

    fn described(verdict: &Verdict<Mount>) -> String {
        let share = share(MountPoint::SystemDefault("/Volumes/home".into()));
        Keeper::new(&Fake::default(), &share, ONCE).describe(verdict)
    }

    fn mount(source: &str, point: &str) -> Mount {
        Mount {
            kind: "smbfs".into(),
            source: source.into(),
            point: point.into(),
        }
    }

    #[test]
    fn an_occupied_place_names_what_stands_there() {
        assert_eq!(
            described(&Verdict::Occupied(mount("//other/home", "/Volumes/home"))),
            "photos: /Volumes/home is taken by //other/home"
        );
    }

    #[test]
    fn a_share_that_stands_elsewhere_names_both_places() {
        assert_eq!(
            described(&Verdict::Elsewhere(mount("//nas/home", "/Volumes/home-1"))),
            "photos: mounted at /Volumes/home-1 instead of /Volumes/home"
        );
    }

    #[test]
    fn every_spelling_of_a_share_takes_the_same_turn() {
        let system = Fake::default();
        for url in ["smb://nas/home", "smb://me@NAS:445/Home"] {
            let mut share = share(MountPoint::SystemDefault("/Volumes/home".into()));
            share.address = Address::from_url(url).expect("a valid address");
            let verdict = ensure(&mut Keeper::new(&system, &share, ONCE));
            assert_eq!(verdict, Verdict::Failed(Failure::NotMounted));
        }
        assert_eq!(system.turns(), ["nas:445/home"; 2]);
    }

    #[test]
    fn a_share_without_a_turn_is_not_mounted() {
        let system = Fake::default();
        system.refuse_turns();
        let share = share(MountPoint::SystemDefault("/Volumes/home".into()));
        let verdict = ensure(&mut Keeper::new(&system, &share, ONCE));
        let refusal = Refusal::Unexplained(Status::new(macos::EIO));
        assert_eq!(verdict, Verdict::Failed(Failure::Refused(refusal)));
        assert_eq!(system.mount_calls(), []);
    }

    fn refused(refusal: Refusal) -> String {
        described(&Verdict::Failed(Failure::Refused(refusal)))
    }

    #[test]
    fn a_refused_password_leads_to_the_keychain() {
        assert_eq!(
            refused(Refusal::Credentials),
            "photos: nas refused the saved password; connect once in Finder and save it in the Keychain"
        );
    }

    #[test]
    fn a_missing_share_is_named() {
        assert_eq!(
            refused(Refusal::MissingShare),
            "photos: nas has no share named home"
        );
    }

    #[test]
    fn an_unexpected_status_is_explained() {
        for (code, meaning) in [
            (5, io::Error::from_raw_os_error(5).to_string()),
            (0, "macOS returned the status 0".to_owned()),
            (-6602, "macOS returned the status -6602".to_owned()),
        ] {
            assert_eq!(
                refused(Refusal::Unexplained(Status::new(code))),
                format!("photos: nas answers, but the mount failed: {meaning}")
            );
        }
    }

    #[test]
    fn an_unreadable_mount_table_is_explained() {
        assert_eq!(
            described(&Verdict::Failed(Failure::Unlocated(Status::new(5)))),
            format!(
                "photos: can't read the mount table: {}",
                io::Error::from_raw_os_error(5)
            )
        );
    }

    #[test]
    fn an_error_without_a_number_still_has_a_status() {
        assert_eq!(status(&io::Error::from_raw_os_error(22)), Status::new(22));
        assert_eq!(status(&io::Error::other("no number")), Status::new(5));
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

    #[test]
    fn a_chosen_directory_is_compared_by_its_real_path() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let root = root.path().canonicalize().expect("a real path");
        fs::create_dir_all(root.join("real")).expect("a directory");
        symlink(root.join("real"), root.join("link")).expect("a link");
        let resolved = root.join("real").join("photos");
        let system = Fake::default();
        system.place_next_mount(
            "//someone@nas/home",
            resolved.to_str().expect("a text path"),
        );
        let share = share(MountPoint::Chosen(root.join("link").join("photos")));
        let verdict = ensure(&mut Keeper::new(&system, &share, ONCE));
        assert_eq!(verdict, Verdict::Mounted);
        let later = observe(&mut Keeper::new(&system, &share, ONCE));
        assert_eq!(later, Verdict::Mounted);
        assert_eq!(system.mount_calls(), [(URL.to_owned(), Some(resolved))]);
    }

    #[test]
    fn a_directory_that_cannot_be_created_stops_the_mount_call() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let file = root.path().join("file");
        fs::write(&file, "").expect("a file");
        let system = Fake::default();
        let share = share(MountPoint::Chosen(file.join("photos")));
        let verdict = ensure(&mut Keeper::new(&system, &share, ONCE));
        assert!(matches!(
            verdict,
            Verdict::Failed(Failure::Refused(Refusal::Unexplained(_)))
        ));
        assert_eq!(system.mount_calls(), []);
    }
}
