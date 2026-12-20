//! What must hold for any input, shared by the corpus replay and the fuzz targets.

use std::collections::BTreeSet;
use std::path::Path;

use mountkeep::{Address, interpret};

pub(crate) fn address(input: &[u8]) {
    let Ok(text) = str::from_utf8(input) else {
        return;
    };
    let parsed = [Address::from_url(text), Address::from_mount_source(text)];
    for address in parsed.iter().flatten() {
        check_address(address);
    }
}

pub(crate) fn config(input: &[u8]) {
    let Ok(text) = str::from_utf8(input) else {
        return;
    };
    let Ok(shares) = interpret(Path::new("config.toml"), text) else {
        return;
    };
    assert_ne!(shares.len(), 0);
    let mut names = BTreeSet::new();
    let mut points = BTreeSet::new();
    for share in &shares {
        check_address(&share.address);
        assert_printable(&share.name);
        let point = share.mount_point.path();
        assert!(point.is_absolute() && point.file_name().is_some());
        assert_printable(point.to_str().expect("a text path"));
        assert!(names.insert(&share.name), "a repeated name");
        assert!(points.insert(point), "a repeated mount point");
    }
}

fn check_address(address: &Address) {
    assert_printable(address.host());
    assert_printable(address.share());
    if let Some(user) = address.user() {
        assert_printable(user);
    }
    assert!(!address.share().contains('/'));
    assert!(!matches!(address.share(), "." | ".."));
    assert!(address.is_served_by(address));
    let again = Address::from_url(address.url()).expect("a readable URL");
    assert_eq!(&again, address);
}

fn assert_printable(text: &str) {
    assert!(
        !text.is_empty() && !text.contains(char::is_control),
        "{text:?}"
    );
}
