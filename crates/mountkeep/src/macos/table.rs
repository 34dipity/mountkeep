#![expect(
    unsafe_code,
    reason = "getfsstat, which lists mounts without touching their servers, has no safe binding"
)]

use std::ffi::{c_char, c_int};
use std::io;

use mountkeep::Mount;

const USUAL_ENTRIES: usize = 64;

pub(super) fn read() -> io::Result<Vec<Mount>> {
    read_from(USUAL_ENTRIES)
}

fn read_from(capacity: usize) -> io::Result<Vec<Mount>> {
    let mut buffer = Vec::with_capacity(capacity);
    fill(&mut buffer)?;
    Ok(buffer.iter().map(mount).collect())
}

/// Fills the capacity of `buffer` with entries of the kernel.
fn fill(buffer: &mut Vec<libc::statfs>) -> io::Result<()> {
    let bytes = buffer.capacity().saturating_mul(size_of::<libc::statfs>());
    let bytes = c_int::try_from(bytes).map_err(io::Error::other)?;
    // SAFETY: the pointer leads to `bytes` writable bytes of the vector's allocation.
    let reported = unsafe { libc::getfsstat(buffer.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    let Ok(reported) = usize::try_from(reported) else {
        return Err(io::Error::last_os_error());
    };
    // SAFETY: the kernel initialized `reported` entries, and never more than the capacity it was given.
    unsafe { buffer.set_len(reported.min(buffer.capacity())) };
    Ok(())
}

fn mount(entry: &libc::statfs) -> Mount {
    Mount::from_fields(
        bytes(&entry.f_fstypename),
        bytes(&entry.f_mntfromname),
        bytes(&entry.f_mntonname),
    )
}

fn bytes(field: &[c_char]) -> impl Iterator<Item = u8> {
    field.iter().map(|character| character.cast_unsigned())
}
