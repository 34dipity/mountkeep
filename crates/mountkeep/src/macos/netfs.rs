#![expect(
    unsafe_code,
    reason = "NetFS.framework, the only silent mount API that reads the Keychain, has no safe binding"
)]

use std::ffi::c_int;
use std::ptr::{self, NonNull};

use mountkeep_core::Status;
use objc2_core_foundation::{CFArray, CFMutableDictionary, CFRetained, CFString, CFType, CFURL};

type Options = CFMutableDictionary<CFString, CFType>;

const UI_OPTION: &str = "UIOption";
const NO_UI: &str = "NoUI";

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

/// Mounts the URL at a place that macOS chooses below `/Volumes`.
pub(super) fn mount(url: &str) -> Status {
    let Some(url) = CFURL::from_string(None, &CFString::from_str(url), None) else {
        return Status::new(libc::ENOTSUP);
    };
    let mut mountpoints = ptr::null_mut();
    // SAFETY: NetFS.h declares this signature, every reference outlives the synchronous call, and `mountpoints` is a writable out pointer.
    let status = unsafe {
        NetFSMountURLSync(
            &url,
            None,
            None,
            None,
            without_dialogs().as_opaque(),
            Options::empty().as_opaque(),
            &raw mut mountpoints,
        )
    };
    if let Some(array) = NonNull::new(mountpoints) {
        // SAFETY: NetFS returns the array with a reference the caller owns, and nothing else releases it.
        drop(unsafe { CFRetained::from_raw(array) });
    }
    Status::new(status)
}

fn without_dialogs() -> CFRetained<Options> {
    let options = Options::empty();
    options.set(
        &CFString::from_static_str(UI_OPTION),
        &CFString::from_static_str(NO_UI),
    );
    options
}
