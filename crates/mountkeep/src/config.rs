use std::collections::BTreeSet;
use std::fs::read_to_string;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::address::{Address, AddressError};

const VOLUMES: &str = "/Volumes";

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("can't read {path}")]
    Unreadable { path: PathBuf, source: io::Error },
    #[error("can't understand {path}")]
    Malformed {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("{0} lists no [[share]]")]
    Empty(PathBuf),
    #[error("a share name is empty or holds a control character: {0:?}")]
    Name(String),
    #[error("the share `{name}` has an unusable url")]
    Address { name: String, source: AddressError },
    #[error(
        "the share `{0}` needs an absolute mount_point below a directory, without control characters"
    )]
    MountPoint(String),
    #[error("the share name `{0}` appears twice")]
    RepeatedName(String),
    #[error("two shares would mount at {0}; give one of them a mount_point")]
    RepeatedMountPoint(PathBuf),
    #[error("no share is named `{0}`")]
    UnknownName(String),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[serde(default)]
    share: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    url: String,
    mount_point: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MountPoint {
    SystemDefault(PathBuf),
    Chosen(PathBuf),
}

impl MountPoint {
    #[must_use]
    pub fn path(&self) -> &Path {
        match self {
            Self::SystemDefault(path) | Self::Chosen(path) => path,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    pub address: Address,
    pub mount_point: MountPoint,
}

impl TryFrom<Entry> for Share {
    type Error = ConfigError;

    fn try_from(entry: Entry) -> Result<Self, Self::Error> {
        let Entry {
            name,
            url,
            mount_point,
        } = entry;
        if name.is_empty() || name.contains(char::is_control) {
            return Err(ConfigError::Name(name));
        }
        let address = match Address::from_url(&url) {
            Ok(address) => address,
            Err(source) => return Err(ConfigError::Address { name, source }),
        };
        let mount_point = match mount_point {
            None => MountPoint::SystemDefault(Path::new(VOLUMES).join(address.share())),
            Some(text) => match chosen(&text) {
                Some(path) => MountPoint::Chosen(path),
                None => return Err(ConfigError::MountPoint(name)),
            },
        };
        Ok(Self {
            name,
            address,
            mount_point,
        })
    }
}

fn chosen(text: &str) -> Option<PathBuf> {
    let path = Path::new(text);
    let usable =
        path.is_absolute() && path.file_name().is_some() && !text.contains(char::is_control);
    usable.then(|| path.to_owned())
}

pub(crate) fn load(path: &Path) -> Result<Vec<Share>, ConfigError> {
    let text = read_to_string(path).map_err(|source| ConfigError::Unreadable {
        path: path.to_owned(),
        source,
    })?;
    interpret(path, &text)
}

/// Reads the shares that the text of the file at `path` lists.
pub fn interpret(path: &Path, text: &str) -> Result<Vec<Share>, ConfigError> {
    let document: Document = toml::from_str(text).map_err(|source| ConfigError::Malformed {
        path: path.to_owned(),
        source,
    })?;
    if document.share.is_empty() {
        return Err(ConfigError::Empty(path.to_owned()));
    }
    distinct(document.share)
}

fn distinct(entries: Vec<Entry>) -> Result<Vec<Share>, ConfigError> {
    let mut names = BTreeSet::new();
    let mut mount_points = BTreeSet::new();
    let mut shares = Vec::new();
    for entry in entries {
        let share = Share::try_from(entry)?;
        if !names.insert(share.name.clone()) {
            return Err(ConfigError::RepeatedName(share.name));
        }
        let mount_point = share.mount_point.path().to_owned();
        if !mount_points.insert(mount_point.clone()) {
            return Err(ConfigError::RepeatedMountPoint(mount_point));
        }
        shares.push(share);
    }
    Ok(shares)
}

/// Keeps the named shares in the order of the file, or every share without a name.
pub(crate) fn select(shares: Vec<Share>, names: &[String]) -> Result<Vec<Share>, ConfigError> {
    if names.is_empty() {
        return Ok(shares);
    }
    if let Some(unknown) = names
        .iter()
        .find(|name| !shares.iter().any(|share| share.name == **name))
    {
        return Err(ConfigError::UnknownName(unknown.clone()));
    }
    Ok(shares
        .into_iter()
        .filter(|share| names.contains(&share.name))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Vec<Share>, ConfigError> {
        interpret(Path::new("config.toml"), text)
    }

    fn outcome(text: &str) -> String {
        read(text).map_or_else(
            |problem| problem.to_string(),
            |shares| format!("{shares:?}"),
        )
    }

    const TWO: &str = r#"
        [[share]]
        name = "photos"
        url = "smb://nas/photos"

        [[share]]
        name = "work"
        url = "smb://office/files"
        mount_point = "/Users/someone/work"
    "#;

    #[test]
    fn a_share_mounts_below_volumes_unless_it_chooses_a_mount_point() {
        let shares = read(TWO).expect("valid shares");
        let points: Vec<_> = shares
            .iter()
            .map(|share| share.mount_point.path())
            .collect();
        assert_eq!(
            points,
            [
                Path::new("/Volumes/photos"),
                Path::new("/Users/someone/work"),
            ]
        );
    }

    #[test]
    fn a_file_is_read_from_its_path() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let path = directory.path().join("config.toml");
        let problem = load(&path).expect_err("a missing file");
        assert_eq!(
            problem.to_string(),
            format!("can't read {}", path.display())
        );
        std::fs::write(&path, TWO).expect("a written file");
        assert_eq!(load(&path).expect("valid shares").len(), 2);
    }

    #[test]
    fn a_file_without_shares_is_refused() {
        for text in ["", "share = []"] {
            assert_eq!(outcome(text), "config.toml lists no [[share]]");
        }
    }

    #[test]
    fn a_malformed_file_and_unknown_keys_are_refused() {
        for text in [
            "[[share",
            "[[share]]\nname = \"a\"",
            "shares = []",
            "[[share]]\nname = \"a\"\nurl = \"smb://nas/x\"\npasword = \"b\"",
        ] {
            assert_eq!(outcome(text), "can't understand config.toml", "{text}");
        }
    }

    #[test]
    fn a_repeated_name_is_refused() {
        let text = r#"
            [[share]]
            name = "a"
            url = "smb://one/x"
            [[share]]
            name = "a"
            url = "smb://two/y"
        "#;
        assert_eq!(outcome(text), "the share name `a` appears twice");
    }

    #[test]
    fn a_repeated_mount_point_is_refused() {
        let text = r#"
            [[share]]
            name = "a"
            url = "smb://one/home"
            [[share]]
            name = "b"
            url = "smb://two/home"
        "#;
        assert_eq!(
            outcome(text),
            "two shares would mount at /Volumes/home; give one of them a mount_point"
        );
    }

    #[test]
    fn relative_rootlike_and_unprintable_mount_points_are_refused() {
        for point in ["work", "~/work", "/", "", "/work/..", "/wo\\nrk"] {
            let text = format!(
                "[[share]]\nname = \"a\"\nurl = \"smb://nas/x\"\nmount_point = \"{point}\""
            );
            assert_eq!(
                outcome(&text),
                "the share `a` needs an absolute mount_point below a directory, without control characters"
            );
        }
    }

    #[test]
    fn empty_and_unprintable_names_are_refused() {
        for name in ["", "a\\nb"] {
            let text = format!("[[share]]\nname = \"{name}\"\nurl = \"smb://nas/x\"");
            assert_eq!(
                outcome(&text),
                format!("a share name is empty or holds a control character: \"{name}\"")
            );
        }
    }

    #[test]
    fn an_unusable_url_names_its_share() {
        let text = "[[share]]\nname = \"a\"\nurl = \"afp://nas/x\"";
        assert_eq!(outcome(text), "the share `a` has an unusable url");
    }
}
