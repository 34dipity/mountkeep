use crate::{Located, Refusal, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Reachable,
    Unreachable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Patience {
    Remains,
    Spent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    match port.locate().map(Located::verdict) {
        Ok(Some(verdict)) => verdict,
        Ok(None) => Verdict::Failed(match port.reach() {
            Reach::Reachable => Failure::NotMounted,
            Reach::Unreachable => Failure::Unreachable,
        }),
        Err(_) => Verdict::Failed(Failure::NotMounted),
    }
}
