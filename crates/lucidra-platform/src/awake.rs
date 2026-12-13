// SPDX-License-Identifier: GPL-3.0-or-later
//! Keeps the system and the display awake while a video or slideshow plays (AC-VIDEO-11,
//! AC-SS-5): an [`Awake`] holds it, dropping it lets the OS sleep again. Cheap OS calls (no
//! thread, no timer). Holds are process-wide reference counted so overlapping holds (e.g. a
//! video and a slideshow) never cancel each other when one drops.
//!
//! - Windows: `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)`.
//!   The state belongs to the calling thread: hold and drop an [`Awake`] on the same thread (the
//!   UI thread does both).
//! - macOS: an IOKit `NoDisplaySleepAssertion` (IOKit and CoreFoundation: system frameworks).
//! - Linux: not yet (`None`).
// ponytail: Linux holds nothing; use org.freedesktop.ScreenSaver.Inhibit (and the portal's
// Inhibit under Flatpak) once a D-Bus client is in the tree (spec out of scope 10).

use std::sync::Mutex;

/// Process-wide reference counter for OS sleep holds: the first hold acquires the OS state and
/// the last release clears it.
pub(crate) struct HoldCount<T> {
    count: usize,
    inner: Option<T>,
}

impl<T> HoldCount<T> {
    pub(crate) const fn new() -> Self {
        Self {
            count: 0,
            inner: None,
        }
    }

    pub(crate) fn acquire(&mut self, start: impl FnOnce() -> Option<T>) -> bool {
        if self.count == 0 {
            let Some(inner) = start() else {
                return false;
            };
            self.inner = Some(inner);
        }
        self.count += 1;
        true
    }

    pub(crate) fn release(&mut self, stop: impl FnOnce(T)) {
        if self.count == 0 {
            return;
        }
        self.count -= 1;
        if self.count == 0
            && let Some(inner) = self.inner.take()
        {
            stop(inner);
        }
    }
}

static HOLDS: Mutex<HoldCount<imp::Token>> = Mutex::new(HoldCount::new());

/// While held, the OS neither sleeps nor turns the display off.
#[derive(Debug)]
pub struct Awake {
    _held: (),
}

impl Awake {
    /// Holds the system awake (`None` where this OS has no way here, or it refused).
    pub fn hold() -> Option<Awake> {
        let mut holds = HOLDS.lock().unwrap_or_else(|e| e.into_inner());
        // Lazy `then` (not `then_some`): constructing `Awake` when `acquire` returns `false`
        // would drop it while `HOLDS` is still locked and deadlock in `Drop`.
        holds.acquire(imp::hold).then(|| Awake { _held: () })
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        let mut holds = HOLDS.lock().unwrap_or_else(|e| e.into_inner());
        holds.release(imp::release);
    }
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::Power::{
        ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };

    pub type Token = ();

    pub fn hold() -> Option<Token> {
        // (it returns the previous state, which may itself be 0: nothing to check)
        // SAFETY: plain flags; no pointers.
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)
        };
        Some(())
    }

    pub fn release(_: Token) {
        // SAFETY: plain flags; back to the default (the OS may sleep).
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::{c_char, c_void};

    pub type Token = u32;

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

    pub fn hold() -> Option<Token> {
        // SAFETY: NUL-terminated literals; the CFStrings are released after the call.
        unsafe {
            let kind = CFStringCreateWithCString(
                std::ptr::null(),
                c"NoDisplaySleepAssertion".as_ptr(),
                UTF8,
            );
            let name = CFStringCreateWithCString(
                std::ptr::null(),
                c"Lucidra is playing media".as_ptr(),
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
            (r == 0).then_some(id)
        }
    }

    pub fn release(id: Token) {
        // SAFETY: an id IOKit gave us, released once.
        unsafe { IOPMAssertionRelease(id) };
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    pub type Token = ();

    pub fn hold() -> Option<Token> {
        None
    }

    pub fn release(_: Token) {}
}

#[cfg(test)]
#[path = "awake_tests.rs"]
mod tests;
