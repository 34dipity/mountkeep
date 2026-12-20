/// What one entry of the mount table means for a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Sighting {
    pub in_place: bool,
    pub serves: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Located<M> {
    Expected,
    Elsewhere(M),
    Occupied(M),
    Absent,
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
