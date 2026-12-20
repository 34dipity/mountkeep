use crate::{Located, Refusal, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Reach {
    Reachable,
    Unreachable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Patience {
    Remains,
    Spent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Failure {
    Unlocated(Status),
    Unreachable,
    Refused(Refusal),
    NotMounted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict<M> {
    Mounted,
    Elsewhere(M),
    Occupied(M),
    Failed(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pause(pub(crate) u16);

impl Pause {
    pub const FIRST: Self = Self(1);
    pub const LONGEST: Self = Self(30);

    fn next(self) -> Self {
        Self(self.0.saturating_mul(2)).min(Self::LONGEST)
    }

    #[must_use]
    pub const fn seconds(self) -> u16 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Attempts(pub(crate) u8);

impl Attempts {
    pub const LIMIT: u8 = 5;
    const NONE: Self = Self(0);

    fn next(self) -> Option<Self> {
        let spent = self.0.saturating_add(1);
        (spent < Self::LIMIT).then_some(Self(spent))
    }
}

/// How long to pause before the next attempt, and how many failures of the limited kind came before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub(crate) pause: Pause,
    pub(crate) attempts: Attempts,
}

impl Progress {
    pub const START: Self = Self {
        pause: Pause::FIRST,
        attempts: Attempts::NONE,
    };

    /// The progress after one more failure, or nothing when no attempt may follow it.
    #[must_use]
    pub fn after(self, failure: Failure) -> Option<Self> {
        let attempts = match failure {
            Failure::Unreachable => self.attempts,
            Failure::Unlocated(_)
            | Failure::NotMounted
            | Failure::Refused(Refusal::Unexplained(_)) => self.attempts.next()?,
            Failure::Refused(Refusal::Credentials | Refusal::MissingShare) => return None,
        };
        Some(Self {
            pause: self.pause.next(),
            attempts,
        })
    }
}

pub trait Port {
    type Mount;

    fn locate(&mut self) -> Result<Located<Self::Mount>, Status>;
    fn reach(&mut self) -> Reach;
    fn mount(&mut self) -> Result<(), Refusal>;
    fn wait(&mut self, pause: Pause) -> Patience;
}

/// Judges a share without mounting it.
pub fn observe<P: Port>(port: &mut P) -> Verdict<P::Mount> {
    match survey(port) {
        Ok(Some(verdict)) => verdict,
        Ok(None) => Verdict::Failed(Failure::NotMounted),
        Err(failure) => Verdict::Failed(failure),
    }
}

/// Mounts an absent share, and repeats a failed attempt while `Progress` and the port's patience allow it.
pub fn ensure<P: Port>(port: &mut P) -> Verdict<P::Mount> {
    let mut progress = Progress::START;
    loop {
        let failure = match attempt(port) {
            Ok(verdict) => return verdict,
            Err(failure) => failure,
        };
        let Some(next) = progress.after(failure) else {
            return Verdict::Failed(failure);
        };
        match port.wait(progress.pause) {
            Patience::Remains => progress = next,
            Patience::Spent => return Verdict::Failed(failure),
        }
    }
}

fn attempt<P: Port>(port: &mut P) -> Result<Verdict<P::Mount>, Failure> {
    if let Some(verdict) = survey(port)? {
        return Ok(verdict);
    }
    port.mount().map_err(Failure::Refused)?;
    located(port)?.ok_or(Failure::NotMounted)
}

/// The verdict of the mount table, or nothing for an absent share whose server answers.
fn survey<P: Port>(port: &mut P) -> Result<Option<Verdict<P::Mount>>, Failure> {
    if let Some(verdict) = located(port)? {
        return Ok(Some(verdict));
    }
    match port.reach() {
        Reach::Reachable => Ok(None),
        Reach::Unreachable => Err(Failure::Unreachable),
    }
}

fn located<P: Port>(port: &mut P) -> Result<Option<Verdict<P::Mount>>, Failure> {
    port.locate()
        .map(Located::verdict)
        .map_err(Failure::Unlocated)
}
