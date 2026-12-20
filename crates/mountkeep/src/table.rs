use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub kind: OsString,
    pub source: OsString,
    pub point: PathBuf,
}

/// Reads the NUL-terminated fields of a kernel entry.
pub fn from_fields(
    kind: impl IntoIterator<Item = u8>,
    source: impl IntoIterator<Item = u8>,
    point: impl IntoIterator<Item = u8>,
) -> Mount {
    Mount {
        kind: text(kind),
        source: text(source),
        point: text(point).into(),
    }
}

fn text(field: impl IntoIterator<Item = u8>) -> OsString {
    OsString::from_vec(field.into_iter().take_while(|byte| *byte != 0).collect())
}
