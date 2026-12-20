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
pub struct Pause(u16);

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

/// Mounts an absent share, and waits for an unreachable server while the port's patience remains.
pub fn ensure<P: Port>(port: &mut P) -> Verdict<P::Mount> {
    let mut pause = Pause::FIRST;
    loop {
        let failure = match attempt(port) {
            Ok(verdict) => return verdict,
            Err(failure) => failure,
        };
        if failure != Failure::Unreachable || port.wait(pause) == Patience::Spent {
            return Verdict::Failed(failure);
        }
        pause = pause.next();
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
