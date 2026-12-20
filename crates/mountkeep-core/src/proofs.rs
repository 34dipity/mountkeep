use super::*;

const DONE: [i32; 2] = [0, 17];
const CREDENTIALS: [i32; 8] = [1, 13, 80, 81, -5045, -5997, -5999, -6004];
const MISSING_SHARE: [i32; 3] = [2, -5998, -6003];

#[kani::proof]
#[kani::unwind(9)]
fn every_status_has_its_named_meaning_or_keeps_its_code() {
    let code: i32 = kani::any();
    let expected = if DONE.contains(&code) {
        Ok(())
    } else if CREDENTIALS.contains(&code) {
        Err(Refusal::Credentials)
    } else if MISSING_SHARE.contains(&code) {
        Err(Refusal::MissingShare)
    } else {
        Err(Refusal::Unexplained(Status::new(code)))
    };
    assert_eq!(Status::new(code).outcome(), expected);
    kani::cover!(expected.is_ok());
    kani::cover!(expected == Err(Refusal::Credentials));
    kani::cover!(expected == Err(Refusal::MissingShare));
    kani::cover!(matches!(expected, Err(Refusal::Unexplained(status)) if status.get() < 0));
}
