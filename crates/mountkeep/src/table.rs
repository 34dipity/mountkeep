use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use mountkeep_core::{Located, Sighting, locate};

use crate::address::Address;

const SMB_FILE_SYSTEM: &str = "smbfs";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub kind: OsString,
    pub source: OsString,
    pub point: PathBuf,
}

impl Mount {
    /// Reads the NUL-terminated fields of a kernel entry.
    pub fn from_fields(
        kind: impl IntoIterator<Item = u8>,
        source: impl IntoIterator<Item = u8>,
        point: impl IntoIterator<Item = u8>,
    ) -> Self {
        Self {
            kind: text(kind),
            source: text(source),
            point: text(point).into(),
        }
    }

    fn serves(&self, address: &Address) -> bool {
        if self.kind != SMB_FILE_SYSTEM {
            return false;
        }
        match self.source.to_str().map(Address::from_mount_source) {
            Some(Ok(mounted)) => address.is_served_by(&mounted),
            Some(Err(_)) | None => false,
        }
    }
}

fn text(field: impl IntoIterator<Item = u8>) -> OsString {
    OsString::from_vec(field.into_iter().take_while(|byte| *byte != 0).collect())
}

/// Finds the share in a mount table listed from the oldest mount to the newest.
#[must_use]
pub fn find(address: &Address, expected: &Path, mounts: Vec<Mount>) -> Located<Mount> {
    locate(mounts.into_iter().map(|mount| {
        let sighting = Sighting {
            in_place: mount.point == expected,
            serves: mount.serves(address),
        };
        (sighting, mount)
    }))
}

#[cfg(test)]
mod tests {
    use std::slice::from_ref;

    use super::*;

    fn mount(kind: &str, source: &str, point: &str) -> Mount {
        Mount {
            kind: kind.into(),
            source: source.into(),
            point: point.into(),
        }
    }

    fn found(mounts: &[Mount]) -> Located<Mount> {
        let address = Address::from_url("smb://nas/home").expect("a valid address");
        find(&address, Path::new("/Volumes/home"), mounts.to_vec())
    }

    #[test]
    fn kernel_fields_end_at_the_first_nul_or_at_their_end() {
        let read = Mount::from_fields(*b"smbfs\0junk", *b"//nas/home", *b"\0/hidden");
        assert_eq!(read, mount("smbfs", "//nas/home", ""));
    }

    #[test]
    fn the_share_at_its_mount_point_is_expected() {
        let mounts = [
            mount("smbfs", "//someone@nas/home", "/private/tmp/second"),
            mount("smbfs", "//someone@nas/home", "/Volumes/home"),
        ];
        assert_eq!(found(&mounts), Located::Expected);
    }

    #[test]
    fn the_share_at_another_point_is_elsewhere_even_when_its_place_is_taken() {
        let mounts = [
            mount("smbfs", "//someone@other/home", "/Volumes/home"),
            mount("smbfs", "//someone@nas/home", "/Volumes/home-1"),
        ];
        assert_eq!(found(&mounts), Located::Elsewhere(mounts[1].clone()));
    }

    #[test]
    fn a_source_that_is_not_text_is_no_share() {
        let occupant = Mount::from_fields(*b"smbfs\0", *b"//nas/home\xff\0", *b"/Volumes/home\0");
        assert_eq!(found(from_ref(&occupant)), Located::Occupied(occupant));
    }

    #[test]
    fn unrelated_mounts_leave_the_share_absent() {
        let mounts = [
            mount("apfs", "/dev/disk3s1", "/"),
            mount("nfs", "nas:/home", "/Users/someone/nas"),
            mount("smbfs", "//someone@nas/homes", "/Volumes/homes"),
        ];
        assert_eq!(found(&mounts), Located::Absent);
    }

    #[test]
    fn another_volume_at_the_mount_point_occupies_it() {
        for occupant in [
            mount("apfs", "/dev/disk9s1", "/Volumes/home"),
            mount("nfs", "//nas/home", "/Volumes/home"),
            mount("smbfs", "unreadable", "/Volumes/home"),
        ] {
            assert_eq!(found(from_ref(&occupant)), Located::Occupied(occupant));
        }
    }
}
