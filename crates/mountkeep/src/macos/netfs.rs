#![expect(
    unsafe_code,
    reason = "NetFS.framework, the only silent mount API that reads the Keychain, has no safe binding"
)]

use std::ffi::c_int;
use std::path::Path;
use std::ptr::{self, NonNull};

use mountkeep_core::Status;
use objc2_core_foundation::{
    CFArray, CFBoolean, CFMutableDictionary, CFRetained, CFString, CFType, CFURL,
};

type Options = CFMutableDictionary<CFString, CFType>;

const UI_OPTION: &str = "UIOption";
const NO_UI: &str = "NoUI";
const MOUNT_AT_MOUNT_DIR: &str = "MountAtMountDir";

#[link(name = "NetFS", kind = "framework")]
unsafe extern "C-unwind" {
    fn NetFSMountURLSync(
        url: &CFURL,
        mountpath: Option<&CFURL>,
        user: Option<&CFString>,
        passwd: Option<&CFString>,
        open_options: &CFMutableDictionary,
        mount_options: &CFMutableDictionary,
        mountpoints: *mut *mut CFArray,
    ) -> c_int;
}

/// Mounts the URL at `directory`, or at a place that macOS chooses below `/Volumes`.
pub(super) fn mount(url: &str, directory: Option<&Path>) -> Status {
    let status = mount_with(url, directory, &without_dialogs(), &Options::empty());
    Status::new(status.unwrap_or(libc::EINVAL))
}

/// Returns the status of the call, or nothing when Core Foundation can't represent the URL or the path.
fn mount_with(
    url: &str,
    directory: Option<&Path>,
    open_options: &Options,
    mount_options: &Options,
) -> Option<c_int> {
    let url = CFURL::from_string(None, &CFString::from_str(url), None)?;
    let directory = match directory {
        None => None,
        Some(path) => {
            mount_options.set(
                &CFString::from_static_str(MOUNT_AT_MOUNT_DIR),
                CFBoolean::new(true),
            );
            Some(CFURL::from_directory_path(path)?)
        },
    };
    let mut mountpoints = ptr::null_mut();
    // SAFETY: NetFS.h declares this signature, every reference outlives the synchronous call, and `mountpoints` is a writable out pointer.
    let status = unsafe {
        NetFSMountURLSync(
            &url,
            directory.as_deref(),
            None,
            None,
            open_options.as_opaque(),
            mount_options.as_opaque(),
            &raw mut mountpoints,
        )
    };
    if let Some(array) = NonNull::new(mountpoints) {
        // SAFETY: NetFS returns the array with a reference the caller owns, and nothing else releases it.
        drop(unsafe { CFRetained::from_raw(array) });
    }
    Some(status)
}

fn without_dialogs() -> CFRetained<Options> {
    let options = Options::empty();
    options.set(
        &CFString::from_static_str(UI_OPTION),
        &CFString::from_static_str(NO_UI),
    );
    options
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::Command;

    use objc2_core_foundation::CFNumber;

    use super::*;

    const FORCE_NEW_SESSION: &str = "ForceNewSession";
    const MOUNT_FLAGS: &str = "MountFlags";

    /// Kept after the test, because a recursive cleanup would descend into a share that failed to unmount.
    fn directory() -> PathBuf {
        let kept = tempfile::tempdir().expect("a temporary directory").keep();
        kept.canonicalize().expect("a real path")
    }

    #[test]
    #[ignore = "mounts the share in MOUNTKEEP_TEST_URL read-only in a separate session"]
    fn the_keychain_answers_without_a_dialog() {
        let url = std::env::var("MOUNTKEEP_TEST_URL").expect("MOUNTKEEP_TEST_URL names a share");
        let place = directory();
        let open_options = without_dialogs();
        open_options.set(
            &CFString::from_static_str(FORCE_NEW_SESSION),
            CFBoolean::new(true),
        );
        let mount_options = Options::empty();
        let flags = CFNumber::new_i32(libc::MNT_RDONLY | libc::MNT_DONTBROWSE);
        mount_options.set(&CFString::from_static_str(MOUNT_FLAGS), &flags);

        let status = mount_with(&url, Some(&place), &open_options, &mount_options);
        let entries = std::fs::read_dir(&place).map(Iterator::count);
        let unmounted = Command::new("/sbin/umount").arg(&place).status();
        std::fs::remove_dir(&place).expect("an empty directory after the unmount");

        assert_eq!(status, Some(0));
        assert!(entries.is_ok_and(|count| count > 0));
        assert!(unmounted.is_ok_and(|exit| exit.success()));
    }
}
