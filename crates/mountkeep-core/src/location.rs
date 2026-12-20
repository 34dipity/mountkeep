/// What one entry of the mount table means for a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
pub fn locate<M>(table: impl IntoIterator<Item = (Sighting, M)>) -> Located<M> {
    let mut occupant = None;
    for (sighting, mount) in table {
        if sighting.in_place {
            occupant = Some((sighting.serves, mount));
        }
    }
    match occupant {
        Some((true, _)) => Located::Expected,
        Some((false, mount)) => Located::Occupied(mount),
        None => Located::Absent,
    }
}
