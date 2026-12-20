#![cfg(test)]

use std::path::Path;

use mountkeep::{Address, ConfigError, Mount, find, interpret};
use mountkeep_core::Located;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use proptest::prelude::*;

const PLACE: &str = "/Volumes/place";

fn name() -> impl Strategy<Value = String> {
    "[^\\p{Cc}/]{1,12}".prop_filter("a path component", |name| name != "." && name != "..")
}

fn host() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9-]{0,10}(\\.[a-z][a-z0-9]{0,5})?"
}

fn encoded(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}

#[test]
fn an_encoded_url_reads_back() {
    proptest!(|(
        user in proptest::option::of(name()),
        host in host(),
        port in 1_u16..,
        share in name(),
    )| {
        let login = user.as_deref().map(|user| format!("{}@", encoded(user)));
        let source = format!("//{}{host}:{port}/{}", login.unwrap_or_default(), encoded(&share));
        let address = Address::from_url(&format!("smb:{source}")).expect("a valid address");
        prop_assert_eq!(address.user(), user.as_deref());
        prop_assert_eq!(address.host(), host);
        prop_assert_eq!(address.port(), port);
        prop_assert_eq!(address.share(), share);
        let mounted = Address::from_mount_source(&source).expect("a valid source");
        prop_assert_eq!(mounted, address);
    });
}

fn smb(server: &str, folder: &str, point: &str) -> Mount {
    Mount {
        kind: "smbfs".into(),
        source: format!("//me@{server}/{}", encoded(folder)).into(),
        point: point.into(),
    }
}

#[test]
fn a_mounted_share_is_found_among_other_mounts() {
    proptest!(|(
        host in host(),
        share in name(),
        others in proptest::collection::vec((host(), name(), "/[a-z]{1,8}"), 0..6),
        position in any::<proptest::sample::Index>(),
        in_place in any::<bool>(),
    )| {
        let wanted = Address::from_url(&format!("smb://{host}/{}", encoded(&share)))
            .expect("a valid address");
        let mut mounts: Vec<_> = others
            .iter()
            .filter(|(other, _, _)| *other != host)
            .map(|(server, folder, point)| smb(server, folder, point))
            .collect();
        let place = Path::new(PLACE);
        prop_assert_eq!(find(&wanted, place, mounts.clone()), Located::Absent);

        let mounted = smb(&host, &share, if in_place { PLACE } else { "/elsewhere/place" });
        mounts.insert(position.index(mounts.len().saturating_add(1)), mounted.clone());
        let expected = if in_place { Located::Expected } else { Located::Elsewhere(mounted) };
        prop_assert_eq!(find(&wanted, place, mounts), expected);
    });
}

#[test]
fn a_list_of_shares_is_read_exactly_when_its_names_and_places_differ() {
    proptest!(|(
        entries in proptest::collection::vec(("[ab]{1,2}", "[xy]{1,2}"), 0..5),
    )| {
        let text = entries.iter().fold(String::new(), |text, (name, share)| {
            format!("{text}[[share]]\nname = \"{name}\"\nurl = \"smb://nas/{share}\"\n")
        });
        let repeated = |key: fn(&(String, String)) -> &String| {
            let mut keys: Vec<_> = entries.iter().map(key).collect();
            keys.sort();
            keys.windows(2).any(|pair| pair[0] == pair[1])
        };
        match interpret(Path::new("config.toml"), &text) {
            Ok(shares) => {
                prop_assert!(!repeated(|(name, _)| name) && !repeated(|(_, share)| share));
                let read: Vec<_> = shares
                    .iter()
                    .map(|share| (share.name.clone(), share.address.share().to_owned()))
                    .collect();
                prop_assert_eq!(read, entries);
            },
            Err(ConfigError::Empty(_)) => prop_assert!(entries.is_empty()),
            Err(ConfigError::RepeatedName(_)) => prop_assert!(repeated(|(name, _)| name)),
            Err(ConfigError::RepeatedMountPoint(_)) => prop_assert!(repeated(|(_, share)| share)),
            Err(problem) => prop_assert!(false, "{problem}"),
        }
    });
}
