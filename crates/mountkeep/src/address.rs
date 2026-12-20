use std::str::Utf8Error;

use percent_encoding::percent_decode_str;
use url::{Host, Url};

const SCHEME: &str = "smb";
const DEFAULT_PORT: u16 = 445;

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
    host: String,
    port: u16,
    user: Option<String>,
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
        let host = match url.host() {
            Some(Host::Domain(name)) => decoded(name)?,
            Some(Host::Ipv4(address)) => address.to_string(),
            Some(Host::Ipv6(address)) => address.to_string(),
            None => return Err(AddressError::Server),
        };
        if url.query().is_some() || url.fragment().is_some() {
            return Err(AddressError::Share);
        }
        let share = decoded(url.path().trim_matches('/'))?;
        if share.contains('/') || matches!(share.as_str(), "" | "." | "..") {
            return Err(AddressError::Share);
        }
        let user = match url.username() {
            "" => None,
            user => Some(decoded(user)?),
        };
        Ok(Self {
            host,
            port: url.port().unwrap_or(DEFAULT_PORT),
            user,
            share,
            url: url.into(),
        })
    }

    /// Reads the `//user@server/share` form of the mount table.
    pub fn from_mount_source(source: &str) -> Result<Self, AddressError> {
        Self::from_url(&format!("{SCHEME}:{source}"))
    }

    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    #[must_use]
    pub fn user(&self) -> Option<&str> {
        self.user.as_deref()
    }

    #[must_use]
    pub fn share(&self) -> &str {
        &self.share
    }

    /// Whether a mount of `mounted` gives this address what it asks for, whoever mounted it when it names no user.
    #[must_use]
    pub fn is_served_by(&self, mounted: &Self) -> bool {
        let user_matches = match (&self.user, &mounted.user) {
            (None, _) => true,
            (Some(wanted), Some(actual)) => wanted.eq_ignore_ascii_case(actual),
            (Some(_), None) => false,
        };
        user_matches
            && self.port == mounted.port
            && self.host.eq_ignore_ascii_case(&mounted.host)
            && self.share.eq_ignore_ascii_case(&mounted.share)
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

    fn source(text: &str) -> Address {
        Address::from_mount_source(text).expect("a valid mount source")
    }

    #[test]
    fn only_a_url_with_a_user_asks_who_mounted_the_share() {
        let by_someone = source("//someone@nas/home");
        assert!(address("smb://Someone@nas/home").is_served_by(&by_someone));
        assert!(!address("smb://other@nas/home").is_served_by(&by_someone));
        let by_nobody = source("//nas/home");
        assert!(address("smb://nas/home").is_served_by(&by_nobody));
        assert!(!address("smb://other@nas/home").is_served_by(&by_nobody));
        assert!(address("smb://guest@nas/home").is_served_by(&source("//guest:@nas/home")));
    }

    #[test]
    fn another_server_share_or_port_is_another_address() {
        let mounted = source("//someone@nas/home");
        assert!(address("smb://nas/home").is_served_by(&mounted));
        assert!(address("smb://NAS/Home/").is_served_by(&mounted));
        assert!(address("smb://nas:445/home").is_served_by(&mounted));
        assert!(!address("smb://nas2/home").is_served_by(&mounted));
        assert!(!address("smb://nas/homes").is_served_by(&mounted));
        assert!(!address("smb://nas:4450/home").is_served_by(&mounted));
    }

    #[test]
    fn every_part_is_read_and_decoded() {
        let full = address("smb://some%20one@nas:4450/%E5%86%99%E7%9C%9F%202026/");
        assert_eq!(full.port(), 4450);
        assert_eq!(full.user(), Some("some one"));
        assert_eq!(full.share(), "写真 2026");
        let short = address("smb://nas/home");
        assert_eq!(short.url(), "smb://nas/home");
        assert_eq!(short.port(), 445);
        assert_eq!(short.user(), None);
    }

    #[test]
    fn a_host_is_a_decoded_name_or_an_ip_address_without_brackets() {
        for (url, host) in [
            ("smb://nas.example/home", "nas.example"),
            ("smb://n%61s/home", "nas"),
            ("smb://192.0.2.7/home", "192.0.2.7"),
            ("smb://[2001:db8::7]/home", "2001:db8::7"),
        ] {
            assert_eq!(address(url).host(), host);
        }
    }

    #[test]
    fn encoded_and_literal_share_names_agree() {
        let wanted = address("smb://nas/写真 2026");
        assert_eq!(wanted.share(), "写真 2026");
        assert!(wanted.is_served_by(&source("//someone@nas/%E5%86%99%E7%9C%9F%202026")));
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
            (
                "a URL part isn't UTF-8",
                &["smb://nas/%FF", "smb://%FF@nas/home", "smb://%FF/home"],
            ),
            (
                "a URL part holds a control character",
                &[
                    "smb://nas/home%0A",
                    "smb://nas/%00",
                    "smb://some%0Aone@nas/home",
                    "smb://na%0As/home",
                ],
            ),
        ] {
            for text in texts {
                let read = Address::from_url(text).map_err(|refusal| refusal.to_string());
                assert_eq!(read, Err(problem.to_owned()), "{text}");
            }
        }
    }
}
