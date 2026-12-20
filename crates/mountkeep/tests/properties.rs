#![cfg(test)]

use std::path::Path;

use mountkeep::{Address, Mount, find};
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
