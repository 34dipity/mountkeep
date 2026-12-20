use mountkeep_core::{Refusal, Status};

#[test]
fn statuses_have_their_documented_meaning() {
    for done in [0, 17] {
        assert_eq!(Status::new(done).outcome(), Ok(()), "{done}");
    }
    for code in [60, 65, -1, -6602, i32::MIN, i32::MAX] {
        let status = Status::new(code);
        assert_eq!(status.get(), code);
        assert_eq!(status.outcome(), Err(Refusal::Unexplained(status)));
    }
}
