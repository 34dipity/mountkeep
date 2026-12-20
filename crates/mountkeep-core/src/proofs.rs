use super::*;

/// Five waits separate six attempts, one more than `Attempts::LIMIT` lets fail without an explanation.
/// The harness on `Progress` covers longer runs by induction.
const WAITS: u8 = 5;
const ENTRIES: usize = 4;

const DONE: [i32; 2] = [0, 17];
const CREDENTIALS: [i32; 8] = [1, 13, 80, 81, -5045, -5997, -5999, -6004];
const MISSING_SHARE: [i32; 3] = [2, -5998, -6003];

impl kani::Arbitrary for Progress {
    fn any() -> Self {
        let progress = Self {
            pause: Pause(kani::any()),
            attempts: Attempts(kani::any()),
        };
        kani::assume(holds(progress));
        progress
    }
}

fn holds(progress: Progress) -> bool {
    progress.pause >= Pause::FIRST
        && progress.pause <= Pause::LONGEST
        && progress.attempts.0 < Attempts::LIMIT
}

#[derive(Debug)]
struct Anything {
    waits: u8,
    table: Option<Result<Located<u8>, Status>>,
    reachable: bool,
    mounts: u8,
    final_refusals: u8,
}

impl Anything {
    const fn new() -> Self {
        Self {
            waits: 0,
            table: None,
            reachable: false,
            mounts: 0,
            final_refusals: 0,
        }
    }
}

fn any_result<T: kani::Arbitrary, E: kani::Arbitrary>() -> Result<T, E> {
    if kani::any() {
        Ok(kani::any())
    } else {
        Err(kani::any())
    }
}

impl Port for Anything {
    type Mount = u8;

    fn locate(&mut self) -> Result<Located<u8>, Status> {
        let table = any_result();
        self.table = Some(table);
        table
    }

    fn reach(&mut self) -> Reach {
        let reach: Reach = kani::any();
        self.reachable = matches!(reach, Reach::Reachable);
        reach
    }

    fn mount(&mut self) -> Result<(), Refusal> {
        assert!(self.reachable);
        assert_eq!(self.table, Some(Ok(Located::Absent)));
        assert_eq!(self.final_refusals, 0);
        self.reachable = false;
        self.mounts += 1;
        let result = any_result();
        match result {
            Err(Refusal::Credentials | Refusal::MissingShare) => self.final_refusals += 1,
            Err(Refusal::Unexplained(_)) | Ok(()) => {},
        }
        result
    }

    fn wait(&mut self, pause: Pause) -> Patience {
        assert!(pause >= Pause::FIRST && pause <= Pause::LONGEST);
        assert_eq!(self.final_refusals, 0);
        if self.waits == WAITS {
            return Patience::Spent;
        }
        self.waits += 1;
        kani::any()
    }
}

#[kani::proof]
#[kani::unwind(7)]
fn a_run_mounts_only_an_absent_reachable_share_and_reports_the_table() {
    let mut port = Anything::new();
    let verdict = ensure(&mut port);
    match verdict {
        Verdict::Mounted => assert_eq!(port.table, Some(Ok(Located::Expected))),
        Verdict::Elsewhere(mount) => assert_eq!(port.table, Some(Ok(Located::Elsewhere(mount)))),
        Verdict::Occupied(mount) => assert_eq!(port.table, Some(Ok(Located::Occupied(mount)))),
        Verdict::Failed(_) => assert!(matches!(port.table, Some(Ok(Located::Absent) | Err(_)))),
    }
    assert!(port.mounts <= Attempts::LIMIT);
    kani::cover!(verdict == Verdict::Mounted && port.mounts == 0);
    kani::cover!(verdict == Verdict::Mounted && port.mounts == Attempts::LIMIT);
    kani::cover!(matches!(verdict, Verdict::Elsewhere(_)) && port.mounts == 1);
    kani::cover!(matches!(verdict, Verdict::Occupied(_)));
    kani::cover!(verdict == Verdict::Failed(Failure::Unreachable));
    kani::cover!(verdict == Verdict::Failed(Failure::NotMounted));
    kani::cover!(verdict == Verdict::Failed(Failure::Refused(Refusal::Credentials)));
    kani::cover!(matches!(port.table, Some(Err(_))));
    kani::cover!(port.waits == WAITS);
}

#[kani::proof]
#[kani::should_panic]
#[kani::unwind(7)]
fn a_run_can_end_without_a_mount() {
    assert_eq!(ensure(&mut Anything::new()), Verdict::Mounted);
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
fn the_first_progress_holds() {
    assert!(holds(Progress::START));
}

/// Every step keeps the bounds, and every failure that could repeat a refused mount spends an attempt.
/// No run of any length therefore calls the mount more than `Attempts::LIMIT` times without success.
#[kani::proof]
fn a_step_holds_and_spends_an_attempt_on_an_unexplained_failure() {
    let progress: Progress = kani::any();
    let failure: Failure = kani::any();
    let next = progress.after(failure);
    match failure {
        Failure::Refused(Refusal::Credentials | Refusal::MissingShare) => assert!(next.is_none()),
        Failure::Unreachable => {
            assert!(next.is_some_and(|next| next.attempts == progress.attempts));
        },
        Failure::Unlocated(_) | Failure::NotMounted | Failure::Refused(Refusal::Unexplained(_)) => {
            match next {
                Some(next) => assert_eq!(next.attempts.0, progress.attempts.0 + 1),
                None => assert_eq!(progress.attempts.0 + 1, Attempts::LIMIT),
            }
        },
    }
    if let Some(next) = next {
        assert!(holds(next));
        assert!(next.pause > progress.pause || next.pause == Pause::LONGEST);
    }
    kani::cover!(next.is_none() && matches!(failure, Failure::NotMounted));
    kani::cover!(next.is_some_and(|next| next.pause == Pause::LONGEST));
    kani::cover!(next.is_some_and(|next| next.pause < Pause::LONGEST));
}

#[kani::proof]
#[kani::should_panic]
fn a_step_can_end_the_run() {
    let progress: Progress = kani::any();
    assert!(progress.after(kani::any()).is_some());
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
