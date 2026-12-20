#![cfg(test)]

use mountkeep::Address;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use proptest::prelude::*;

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
