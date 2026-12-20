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
    Status::new(request(url, directory).unwrap_or(libc::EINVAL))
}

/// Returns the status of the call, or nothing when Core Foundation can't represent the URL or the path.
fn request(url: &str, directory: Option<&Path>) -> Option<c_int> {
    let url = CFURL::from_string(None, &CFString::from_str(url), None)?;
    let mount_options = Options::empty();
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
            without_dialogs().as_opaque(),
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
