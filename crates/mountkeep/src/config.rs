use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::address::{Address, AddressError};

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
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
}

#[derive(Debug, Deserialize)]
struct Document {
    #[serde(default)]
    share: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    name: String,
    url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    pub address: Address,
}

impl TryFrom<Entry> for Share {
    type Error = ConfigError;

    fn try_from(entry: Entry) -> Result<Self, Self::Error> {
        let Entry { name, url } = entry;
        if name.is_empty() || name.contains(char::is_control) {
            return Err(ConfigError::Name(name));
        }
        let address = match Address::from_url(&url) {
            Ok(address) => address,
            Err(source) => return Err(ConfigError::Address { name, source }),
        };
        Ok(Self { name, address })
    }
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
    document.share.into_iter().map(Share::try_from).collect()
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

    #[test]
    fn a_file_without_shares_is_refused() {
        for text in ["", "share = []"] {
            assert_eq!(outcome(text), "config.toml lists no [[share]]");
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
