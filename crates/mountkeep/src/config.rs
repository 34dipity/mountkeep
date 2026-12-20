use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("can't understand {path}")]
    Malformed {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("{0} lists no [[share]]")]
    Empty(PathBuf),
}

#[derive(Debug, Deserialize)]
struct Document {
    #[serde(default)]
    share: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub name: String,
}

impl From<Entry> for Share {
    fn from(entry: Entry) -> Self {
        Self { name: entry.name }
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
    Ok(document.share.into_iter().map(Share::from).collect())
}
