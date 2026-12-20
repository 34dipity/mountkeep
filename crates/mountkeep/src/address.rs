use std::str::Utf8Error;

use url::Url;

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

pub fn from_url(text: &str) -> Result<Address, AddressError> {
    let url = Url::parse(text)?;
    Ok(Address { url: url.into() })
}
