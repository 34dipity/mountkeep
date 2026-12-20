use std::str::Utf8Error;

use url::Url;

const SCHEME: &str = "smb";

#[derive(Debug, thiserror::Error)]
pub enum AddressError {
    #[error("not a URL")]
    Malformed(#[from] url::ParseError),
    #[error("the scheme `{0}` is unsupported; use smb")]
    Scheme(String),
    #[error("the URL names no server")]
    Server,
    #[error("the URL must name exactly one share, as in smb://server/share")]
    Share,
    #[error("a password in the URL would be stored in plain text; save it in the Keychain instead")]
    Password,
    #[error("a URL part isn't UTF-8")]
    Encoding(#[from] Utf8Error),
    #[error("a URL part holds a control character")]
    Control,
}

/// One share of one SMB server, as a URL or a mount table entry names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    url: String,
}

impl Address {
    pub fn from_url(text: &str) -> Result<Self, AddressError> {
        let url = Url::parse(text)?;
        if url.scheme() != SCHEME {
            return Err(AddressError::Scheme(url.scheme().to_owned()));
        }
        if url.host().is_none() {
            return Err(AddressError::Server);
        }
        Ok(Self { url: url.into() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unusable_urls_name_their_problem() {
        let refused = |text| Address::from_url(text).expect_err("a refused address");
        assert!(matches!(refused("nas/home"), AddressError::Malformed(_)));
        assert!(matches!(refused("afp://nas/home"), AddressError::Scheme(_)));
        for text in ["smb:///home", "smb:/home", "smb:home"] {
            assert!(matches!(refused(text), AddressError::Server), "{text}");
        }
    }
}
