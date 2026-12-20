use mountkeep_core::{Refusal, Status, locate};

#[test]
fn unrelated_mounts_leave_the_share_absent() {
    assert_eq!(format!("{:?}", locate::<u8>([])), "Absent");
}

#[test]
fn statuses_have_their_documented_meaning() {
    for done in [0, 17] {
        assert_eq!(Status::new(done).outcome(), Ok(()), "{done}");
    }
    for refused in [1, 13, 80, 81, -5045, -5997, -5999, -6004] {
        assert_eq!(
            Status::new(refused).outcome(),
            Err(Refusal::Credentials),
            "{refused}"
        );
    }
    for missing in [2, -5998, -6003] {
        assert_eq!(
            Status::new(missing).outcome(),
            Err(Refusal::MissingShare),
            "{missing}"
        );
    }
    for code in [60, 65, -1, -6602, i32::MIN, i32::MAX] {
        let status = Status::new(code);
        assert_eq!(status.get(), code);
        assert_eq!(status.outcome(), Err(Refusal::Unexplained(status)));
    }
}
