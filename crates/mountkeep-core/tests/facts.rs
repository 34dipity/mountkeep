use mountkeep_core::{Located, Refusal, Sighting, Status, locate};

const IN_PLACE: Sighting = Sighting {
    in_place: true,
    serves: true,
};
const OCCUPANT: Sighting = Sighting {
    in_place: true,
    serves: false,
};
const ELSEWHERE: Sighting = Sighting {
    in_place: false,
    serves: true,
};
const UNRELATED: Sighting = Sighting {
    in_place: false,
    serves: false,
};

fn located(table: &[Sighting]) -> Located<usize> {
    locate(table.iter().copied().zip(0..))
}

#[test]
fn the_share_in_its_place_is_expected_whatever_else_is_mounted() {
    assert_eq!(located(&[IN_PLACE]), Located::Expected);
    assert_eq!(
        located(&[ELSEWHERE, UNRELATED, IN_PLACE, ELSEWHERE]),
        Located::Expected
    );
    assert_eq!(located(&[OCCUPANT, IN_PLACE]), Located::Expected);
}

#[test]
fn the_oldest_mount_of_the_share_is_reported_when_its_place_shows_something_else() {
    assert_eq!(
        located(&[UNRELATED, ELSEWHERE, ELSEWHERE]),
        Located::Elsewhere(1)
    );
    assert_eq!(located(&[OCCUPANT, ELSEWHERE]), Located::Elsewhere(1));
    assert_eq!(located(&[IN_PLACE, OCCUPANT]), Located::Elsewhere(0));
}

#[test]
fn another_volume_in_the_place_occupies_it() {
    assert_eq!(
        located(&[OCCUPANT, UNRELATED, OCCUPANT]),
        Located::Occupied(2)
    );
}

#[test]
fn unrelated_mounts_leave_the_share_absent() {
    assert_eq!(located(&[]), Located::Absent);
    assert_eq!(located(&[UNRELATED, UNRELATED]), Located::Absent);
}

#[test]
fn the_mount_table_alone_judges_every_share_but_an_absent_one() {
    for located in [
        Located::Expected,
        Located::Elsewhere("other"),
        Located::Occupied("other"),
    ] {
        assert!(located.verdict().is_some(), "{located:?}");
    }
    assert!(Located::<&str>::Absent.verdict().is_none());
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
