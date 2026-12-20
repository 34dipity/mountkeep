use std::str::Utf8Error;

use percent_encoding::percent_decode_str;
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
    share: String,
}

impl Address {
    pub fn from_url(text: &str) -> Result<Self, AddressError> {
        let url = Url::parse(text)?;
        if url.scheme() != SCHEME {
            return Err(AddressError::Scheme(url.scheme().to_owned()));
        }
        if url.password().is_some() {
            return Err(AddressError::Password);
        }
        if url.host().is_none() {
            return Err(AddressError::Server);
        }
        if url.query().is_some() || url.fragment().is_some() {
            return Err(AddressError::Share);
        }
        let share = decoded(url.path().trim_matches('/'))?;
        if share.contains('/') || matches!(share.as_str(), "" | "." | "..") {
            return Err(AddressError::Share);
        }
        Ok(Self {
            share,
            url: url.into(),
        })
    }

    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    #[must_use]
    pub fn share(&self) -> &str {
        &self.share
    }
}

fn decoded(text: &str) -> Result<String, AddressError> {
    let text = percent_decode_str(text).decode_utf8()?;
    if text.contains(char::is_control) {
        return Err(AddressError::Control);
    }
    Ok(text.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> Address {
        Address::from_url(text).expect("a valid address")
    }

    #[test]
    fn every_part_is_read_and_decoded() {
        let full = address("smb://nas/%E5%86%99%E7%9C%9F%202026/");
        assert_eq!(full.share(), "写真 2026");
        let short = address("smb://nas/home");
        assert_eq!(short.url(), "smb://nas/home");
    }

    #[test]
    fn unusable_urls_name_their_problem() {
        for (problem, texts) in [
            ("not a URL", &["nas/home"][..]),
            (
                "the scheme `afp` is unsupported; use smb",
                &["afp://nas/home"],
            ),
            (
                "the URL names no server",
                &["smb:///home", "smb:/home", "smb:home"],
            ),
            (
                "the URL must name exactly one share, as in smb://server/share",
                &[
                    "smb://nas",
                    "smb://nas/",
                    "smb://nas/home/photos",
                    "smb://nas/home%2Fphotos",
                    "smb://nas/%2E",
                    "smb://nas/%2E%2E",
                    "smb://nas/home?a",
                    "smb://nas/home#a",
                ],
            ),
            (
                "a password in the URL would be stored in plain text; save it in the Keychain instead",
                &["smb://someone:secret@nas/home"],
            ),
            ("a URL part isn't UTF-8", &["smb://nas/%FF"]),
            (
                "a URL part holds a control character",
                &["smb://nas/home%0A", "smb://nas/%00"],
            ),
        ] {
            for text in texts {
                let read = Address::from_url(text).map_err(|refusal| refusal.to_string());
                assert_eq!(read, Err(problem.to_owned()), "{text}");
            }
        }
    }
}
