use super::*;

const ENTRIES: usize = 4;

const DONE: [i32; 2] = [0, 17];
const CREDENTIALS: [i32; 8] = [1, 13, 80, 81, -5045, -5997, -5999, -6004];
const MISSING_SHARE: [i32; 3] = [2, -5998, -6003];

#[derive(Debug)]
struct Anything {
    waits: u8,
    table: Option<Result<Located<u8>, Status>>,
    reachable: bool,
    mounts: u8,
}

impl Anything {
    const fn new() -> Self {
        Self {
            waits: 0,
            table: None,
            reachable: false,
            mounts: 0,
        }
    }
}

impl Port for Anything {
    type Mount = u8;

    fn locate(&mut self) -> Result<Located<u8>, Status> {
        let table = if kani::any() {
            Ok(kani::any())
        } else {
            Err(Status::new(kani::any()))
        };
        self.table = Some(table);
        table
    }

    fn reach(&mut self) -> Reach {
        let reach: Reach = kani::any();
        self.reachable = matches!(reach, Reach::Reachable);
        reach
    }

    fn mount(&mut self) -> Result<(), Refusal> {
        self.mounts += 1;
        Ok(())
    }

    fn wait(&mut self, _pause: Pause) -> Patience {
        self.waits += 1;
        kani::any()
    }
}

#[kani::proof]
fn an_observation_never_mounts_and_never_waits() {
    let mut port = Anything::new();
    let verdict = observe(&mut port);
    assert_eq!(port.mounts, 0);
    assert_eq!(port.waits, 0);
    let expected = match port.table {
        Some(Ok(Located::Expected)) => Verdict::Mounted,
        Some(Ok(Located::Elsewhere(mount))) => Verdict::Elsewhere(mount),
        Some(Ok(Located::Occupied(mount))) => Verdict::Occupied(mount),
        Some(Ok(Located::Absent)) if port.reachable => Verdict::Failed(Failure::NotMounted),
        Some(Ok(Located::Absent)) => Verdict::Failed(Failure::Unreachable),
        Some(Err(status)) => Verdict::Failed(Failure::Unlocated(status)),
        None => unreachable!("the mount table was never read"),
    };
    assert_eq!(verdict, expected);
    kani::cover!(verdict == Verdict::Failed(Failure::NotMounted));
    kani::cover!(verdict == Verdict::Failed(Failure::Unreachable));
    kani::cover!(matches!(verdict, Verdict::Failed(Failure::Unlocated(_))));
}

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

#[kani::proof]
#[kani::unwind(6)]
fn only_the_newest_mount_in_place_makes_a_share_expected() {
    let table: [Sighting; ENTRIES] = kani::any();
    let length: usize = kani::any_where(|length| *length <= ENTRIES);
    let entries = || table.iter().copied().zip(0_usize..).take(length);

    let mut newest_in_place = None;
    let mut oldest_serving = None;
    for (sighting, index) in entries() {
        if sighting.in_place {
            newest_in_place = Some((index, sighting.serves));
        }
        if sighting.serves && oldest_serving.is_none() {
            oldest_serving = Some(index);
        }
    }

    let located = locate(entries());
    match located {
        Located::Expected => assert!(matches!(newest_in_place, Some((_, true)))),
        Located::Elsewhere(index) => {
            assert_eq!(oldest_serving, Some(index));
            assert!(!matches!(newest_in_place, Some((_, true))));
        },
        Located::Occupied(index) => {
            assert_eq!(newest_in_place, Some((index, false)));
            assert!(oldest_serving.is_none());
        },
        Located::Absent => assert!(newest_in_place.is_none() && oldest_serving.is_none()),
    }
    kani::cover!(located == Located::Expected && length == ENTRIES);
    kani::cover!(matches!(located, Located::Elsewhere(_)) && newest_in_place.is_some());
    kani::cover!(matches!(located, Located::Occupied(_)));
    kani::cover!(located == Located::Absent && length == ENTRIES);
}
