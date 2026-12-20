//! What must hold for any input, shared by the corpus replay and the fuzz targets.

use mountkeep::Address;

pub(crate) fn address(input: &[u8]) {
    let Ok(text) = str::from_utf8(input) else {
        return;
    };
    let parsed = [Address::from_url(text), Address::from_mount_source(text)];
    for address in parsed.iter().flatten() {
        check_address(address);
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
