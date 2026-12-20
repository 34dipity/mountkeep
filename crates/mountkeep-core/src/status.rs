/// The statuses that `NetFSMountURLSync` returns: `errno` values of macOS when positive, and `NetFS.h` codes when negative.
pub mod macos {
    pub const DONE: i32 = 0;
    pub const EEXIST: i32 = 17;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status(i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Credentials,
    MissingShare,
    Unexplained(Status),
}

/// Reads the status of a mount call, where an existing mount counts as done.
pub const fn outcome(code: i32) -> Result<(), Refusal> {
    match code {
        macos::DONE | macos::EEXIST => Ok(()),
        _ => Err(Refusal::Unexplained(Status(code))),
    }
}
