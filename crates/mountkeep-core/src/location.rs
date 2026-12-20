use crate::Verdict;

/// What one entry of the mount table means for a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Sighting {
    pub in_place: bool,
    pub serves: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Located<M> {
    Expected,
    Elsewhere(M),
    Occupied(M),
    Absent,
}

impl<M> Located<M> {
    /// The verdict that the mount table alone decides, or nothing for a share that isn't mounted.
    #[must_use]
    pub fn verdict(self) -> Option<Verdict<M>> {
        match self {
            Self::Expected => Some(Verdict::Mounted),
            Self::Elsewhere(mount) => Some(Verdict::Elsewhere(mount)),
            Self::Occupied(mount) => Some(Verdict::Occupied(mount)),
            Self::Absent => None,
        }
    }
}

/// Locates a share in a mount table listed from the oldest mount to the newest.
///
/// The newest mount at a point hides the older ones there.
pub fn locate<M: Clone>(table: impl IntoIterator<Item = (Sighting, M)>) -> Located<M> {
    let mut occupant = None;
    let mut serving = None;
    for (sighting, mount) in table {
        if sighting.in_place {
            occupant = Some((sighting.serves, mount.clone()));
        }
        if sighting.serves {
            serving = serving.or(Some(mount));
        }
    }
    match (occupant, serving) {
        (Some((true, _)), _) => Located::Expected,
        (_, Some(mount)) => Located::Elsewhere(mount),
        (Some((false, mount)), None) => Located::Occupied(mount),
        (None, None) => Located::Absent,
    }
}
