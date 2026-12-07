// SPDX-License-Identifier: GPL-3.0-or-later
//! Keeps the system and the display awake while a video plays (AC-VIDEO-11): an [`Awake`] holds
//! it, dropping it lets the OS sleep again. Cheap OS calls (no thread, no timer).
//!
//! - Windows: `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)`.
//!   The state belongs to the calling thread: hold and drop an [`Awake`] on the same thread (the
//!   UI thread does both).
//! - macOS: an IOKit `NoDisplaySleepAssertion` (IOKit and CoreFoundation: system frameworks).
//! - Linux: not yet (`None`).
// ponytail: Linux holds nothing; use org.freedesktop.ScreenSaver.Inhibit (and the portal's
// Inhibit under Flatpak) once a D-Bus client is in the tree (spec out of scope 10).

/// While held, the OS neither sleeps nor turns the display off.
#[derive(Debug)]
pub struct Awake {
    #[cfg(target_os = "macos")]
    id: u32,
    #[cfg(not(target_os = "macos"))]
    _held: (),
}

impl Awake {
    /// Holds the system awake (`None` where this OS has no way here, or it refused).
    pub fn hold() -> Option<Awake> {
        imp::hold()
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        imp::release(self);
    }
}

#[cfg(windows)]
mod imp {
    use super::Awake;
    use windows_sys::Win32::System::Power::{
        ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };

    pub fn hold() -> Option<Awake> {
        // (it returns the previous state, which may itself be 0: nothing to check)
        // SAFETY: plain flags; no pointers.
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)
        };
        Some(Awake { _held: () })
    }

    pub fn release(_: &mut Awake) {
        // SAFETY: plain flags; back to the default (the OS may sleep).
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Awake;
    use std::ffi::{c_char, c_void};

    type CFStringRef = *const c_void;
    const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8
    const LEVEL_ON: u32 = 255; // kIOPMAssertionLevelOn

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            s: *const c_char,
            encoding: u32,
        ) -> CFStringRef;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(
            kind: CFStringRef,
            level: u32,
            name: CFStringRef,
            id: *mut u32,
        ) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    pub fn hold() -> Option<Awake> {
        // SAFETY: NUL-terminated literals; the CFStrings are released after the call.
        unsafe {
            let kind = CFStringCreateWithCString(
                std::ptr::null(),
                c"NoDisplaySleepAssertion".as_ptr(),
                UTF8,
            );
            let name = CFStringCreateWithCString(
                std::ptr::null(),
                c"Lucidra is playing a video".as_ptr(),
                UTF8,
            );
            if kind.is_null() || name.is_null() {
                for s in [kind, name] {
                    if !s.is_null() {
                        CFRelease(s);
                    }
                }
                return None;
            }
            let mut id = 0u32;
            let r = IOPMAssertionCreateWithName(kind, LEVEL_ON, name, &mut id);
            CFRelease(kind);
            CFRelease(name);
            (r == 0).then_some(Awake { id })
        }
    }

    pub fn release(a: &mut Awake) {
        // SAFETY: an id IOKit gave us, released once.
        unsafe { IOPMAssertionRelease(a.id) };
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::Awake;

    pub fn hold() -> Option<Awake> {
        None
    }

    pub fn release(_: &mut Awake) {}
}

#[cfg(test)]
mod tests {
    #[test]
    fn ac_video_11_holding_and_releasing_is_balanced() {
        // (Linux: nothing held; Windows / macOS: the call works on a CI runner and drops cleanly)
        let held = super::Awake::hold();
        if cfg!(any(windows, target_os = "macos")) {
            assert!(held.is_some());
        }
        drop(held);
    }
}
