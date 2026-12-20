/// The statuses that `NetFSMountURLSync` returns: `errno` values of macOS when positive, and `NetFS.h` codes when negative.
pub mod macos {
    pub const DONE: i32 = 0;
    pub const EPERM: i32 = 1;
    pub const ENOENT: i32 = 2;
    pub const EIO: i32 = 5;
    pub const EACCES: i32 = 13;
    pub const EEXIST: i32 = 17;

    pub const EAUTH: i32 = 80;
    pub const ENEEDAUTH: i32 = 81;
    pub const ENETFSPWDNEEDSCHANGE: i32 = -5045;
    pub const ENETFSNOAUTHMECHSUPP: i32 = -5997;
    pub const ENETFSNOSHARESAVAIL: i32 = -5998;
    pub const ENETFSACCOUNTRESTRICTED: i32 = -5999;
    pub const NET_AUTH_ERROR_NO_SHARES_AVAILABLE: i32 = -6003;
    pub const NET_AUTH_ERROR_GUEST_NOT_SUPPORTED: i32 = -6004;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Status(i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Refusal {
    Credentials,
    MissingShare,
    Unexplained(Status),
}

impl Status {
    #[must_use]
    pub const fn new(code: i32) -> Self {
        Self(code)
    }

    #[must_use]
    pub const fn get(self) -> i32 {
        self.0
    }

    /// Reads the status of a mount call, where an existing mount counts as done.
    pub const fn outcome(self) -> Result<(), Refusal> {
        match self.0 {
            macos::DONE | macos::EEXIST => Ok(()),
            macos::EPERM
            | macos::EACCES
            | macos::EAUTH
            | macos::ENEEDAUTH
            | macos::ENETFSPWDNEEDSCHANGE
            | macos::ENETFSNOAUTHMECHSUPP
            | macos::ENETFSACCOUNTRESTRICTED
            | macos::NET_AUTH_ERROR_GUEST_NOT_SUPPORTED => Err(Refusal::Credentials),
            macos::ENOENT
            | macos::ENETFSNOSHARESAVAIL
            | macos::NET_AUTH_ERROR_NO_SHARES_AVAILABLE => Err(Refusal::MissingShare),
            _ => Err(Refusal::Unexplained(self)),
        }
    }
}
