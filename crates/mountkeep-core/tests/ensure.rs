use std::collections::VecDeque;

use mountkeep_core::{
    Attempts, Failure, Located, Patience, Pause, Port, Reach, Refusal, Status, Verdict, ensure,
    observe,
};

#[derive(Debug, Default)]
struct Script {
    tables: VecDeque<Result<Located<&'static str>, Status>>,
    reaches: VecDeque<Reach>,
    mounts: VecDeque<Result<(), Refusal>>,
    waits_allowed: usize,
    pauses: Vec<u16>,
    mounted: usize,
}

impl Port for Script {
    type Mount = &'static str;

    fn locate(&mut self) -> Result<Located<&'static str>, Status> {
        self.tables.pop_front().unwrap_or(Ok(Located::Absent))
    }

    fn reach(&mut self) -> Reach {
        self.reaches.pop_front().unwrap_or(Reach::Reachable)
    }

    fn mount(&mut self) -> Result<(), Refusal> {
        self.mounted = self.mounted.saturating_add(1);
        self.mounts.pop_front().unwrap_or(Err(UNEXPLAINED))
    }

    fn wait(&mut self, pause: Pause) -> Patience {
        if self.pauses.len() == self.waits_allowed {
            return Patience::Spent;
        }
        self.pauses.push(pause.seconds());
        Patience::Remains
    }
}

const STATUS: Status = Status::new(-6602);
const UNEXPLAINED: Refusal = Refusal::Unexplained(STATUS);

#[test]
fn a_mounted_share_is_judged_by_the_table_alone() {
    for (located, verdict) in [
        (Located::Expected, Verdict::Mounted),
        (Located::Elsewhere("other"), Verdict::Elsewhere("other")),
        (Located::Occupied("other"), Verdict::Occupied("other")),
    ] {
        let mut port = Script {
            tables: [Ok(located)].into(),
            ..Script::default()
        };
        assert_eq!(ensure(&mut port), verdict);
        assert_eq!(port.mounted, 0);
        assert_eq!(port.pauses, [0_u16; 0]);
    }
}

#[test]
fn an_absent_share_is_mounted_and_judged_by_the_table_again() {
    for (located, verdict) in [
        (Located::Expected, Verdict::Mounted),
        (Located::Elsewhere("other"), Verdict::Elsewhere("other")),
    ] {
        let mut port = Script {
            tables: [Ok(Located::Absent), Ok(located)].into(),
            mounts: [Ok(())].into(),
            ..Script::default()
        };
        assert_eq!(ensure(&mut port), verdict);
        assert_eq!(port.mounted, 1);
    }
}

#[test]
fn an_unreachable_server_is_awaited_without_a_mount_call() {
    let mut port = Script {
        reaches: [Reach::Unreachable; 8].into(),
        waits_allowed: 7,
        ..Script::default()
    };
    assert_eq!(ensure(&mut port), Verdict::Failed(Failure::Unreachable));
    assert_eq!(port.mounted, 0);
    assert_eq!(port.pauses, [1, 2, 4, 8, 16, 30, 30]);
}

#[test]
fn a_server_that_appears_later_gets_its_share_mounted() {
    let mut port = Script {
        tables: [
            Ok(Located::Absent),
            Ok(Located::Absent),
            Ok(Located::Expected),
        ]
        .into(),
        reaches: [Reach::Unreachable, Reach::Reachable].into(),
        mounts: [Ok(())].into(),
        waits_allowed: 1,
        ..Script::default()
    };
    assert_eq!(ensure(&mut port), Verdict::Mounted);
    assert_eq!(port.mounted, 1);
}

#[test]
fn refused_credentials_and_missing_shares_are_never_repeated() {
    for refusal in [Refusal::Credentials, Refusal::MissingShare] {
        let mut port = Script {
            mounts: [Err(refusal)].into(),
            waits_allowed: usize::MAX,
            ..Script::default()
        };
        assert_eq!(
            ensure(&mut port),
            Verdict::Failed(Failure::Refused(refusal))
        );
        assert_eq!(port.mounted, 1);
        assert_eq!(port.pauses, [0_u16; 0]);
    }
}

#[test]
fn failures_without_an_explanation_stop_at_the_limit() {
    let limit = usize::from(Attempts::LIMIT);
    for (result, failure) in [
        (Err(UNEXPLAINED), Failure::Refused(UNEXPLAINED)),
        (Ok(()), Failure::NotMounted),
    ] {
        let mut port = Script {
            mounts: vec![result; limit].into(),
            waits_allowed: usize::MAX,
            ..Script::default()
        };
        assert_eq!(ensure(&mut port), Verdict::Failed(failure));
        assert_eq!(port.mounted, limit);
        assert_eq!(port.pauses, [1, 2, 4, 8]);
    }
}

#[test]
fn time_spent_unreachable_costs_no_attempt() {
    let limit = usize::from(Attempts::LIMIT);
    let mut reaches = vec![Reach::Unreachable; 20];
    reaches.extend([Reach::Reachable; 20]);
    let mut port = Script {
        reaches: reaches.into(),
        waits_allowed: usize::MAX,
        ..Script::default()
    };
    assert_eq!(
        ensure(&mut port),
        Verdict::Failed(Failure::Refused(UNEXPLAINED))
    );
    assert_eq!(port.mounted, limit);
}

#[test]
fn an_unreadable_mount_table_never_leads_to_a_mount() {
    let mut port = Script {
        tables: vec![Err(STATUS); usize::from(Attempts::LIMIT)].into(),
        waits_allowed: usize::MAX,
        ..Script::default()
    };
    assert_eq!(
        ensure(&mut port),
        Verdict::Failed(Failure::Unlocated(STATUS))
    );
    assert_eq!(port.mounted, 0);
    assert_eq!(port.pauses, [1, 2, 4, 8]);
}

#[test]
fn an_observation_reports_what_it_sees_and_never_mounts() {
    for (located, reach, verdict) in [
        (Ok(Located::Expected), Reach::Unreachable, Verdict::Mounted),
        (
            Ok(Located::Occupied("other")),
            Reach::Unreachable,
            Verdict::Occupied("other"),
        ),
        (
            Ok(Located::Absent),
            Reach::Reachable,
            Verdict::Failed(Failure::NotMounted),
        ),
        (
            Ok(Located::Absent),
            Reach::Unreachable,
            Verdict::Failed(Failure::Unreachable),
        ),
        (
            Err(STATUS),
            Reach::Reachable,
            Verdict::Failed(Failure::Unlocated(STATUS)),
        ),
    ] {
        let mut port = Script {
            tables: [located].into(),
            reaches: [reach].into(),
            waits_allowed: usize::MAX,
            ..Script::default()
        };
        assert_eq!(observe(&mut port), verdict);
        assert_eq!(port.mounted, 0);
        assert_eq!(port.pauses, [0_u16; 0]);
    }
}
