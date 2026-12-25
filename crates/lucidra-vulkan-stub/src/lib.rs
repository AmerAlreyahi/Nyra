// SPDX-License-Identifier: GPL-3.0-or-later
//! A `vulkan-1.dll` for the Windows PCs that have none (it comes with a graphics driver; a virtual
//! machine or a PC on Microsoft's basic driver lacks it). The libmpv Nyra ships names it in its import
//! table, so without one Windows refuses to load libmpv at all and no film or song plays (found
//! 2026-12-24 on a clean Windows 10). Nyra never plays through Vulkan: this one only has to be there,
//! and answers "no Vulkan here" to whoever asks.
//!
//! It is loaded only when the system has none (`lucidra_player::mpv::vulkan`). The names are the ones
//! libmpv's import table lists; `packaging/windows/check-dlls.py` fails the build when that changes.
#![cfg(windows)]
use std::ffi::c_void;

/// `VK_ERROR_INITIALIZATION_FAILED`.
const NONE: i32 = -3;

/// "Not known" for every function asked for by name: how a Vulkan user learns there is none.
#[unsafe(no_mangle)]
pub extern "system" fn vkGetInstanceProcAddr(_: *mut c_void, _: *const u8) -> *const c_void {
    std::ptr::null()
}

/// The rest take a handle only a working Vulkan gives out: never reached.
macro_rules! none {
    ($($name:ident($($arg:ty),*);)*) => {$(
        #[unsafe(no_mangle)]
        pub extern "system" fn $name($(_: $arg),*) -> i32 { NONE }
    )*};
}
none! {
    vkCreateDisplayPlaneSurfaceKHR(*mut c_void, *const c_void, *const c_void, *mut c_void);
    vkEnumeratePhysicalDevices(*mut c_void, *mut u32, *mut c_void);
    vkGetDisplayModePropertiesKHR(*mut c_void, u64, *mut u32, *mut c_void);
    vkGetDisplayPlaneSupportedDisplaysKHR(*mut c_void, u32, *mut u32, *mut c_void);
    vkGetPhysicalDeviceDisplayPlanePropertiesKHR(*mut c_void, *mut u32, *mut c_void);
    vkGetPhysicalDeviceDisplayPropertiesKHR(*mut c_void, *mut u32, *mut c_void);
    vkGetPhysicalDeviceProperties(*mut c_void, *mut c_void);
    vkGetPhysicalDeviceProperties2(*mut c_void, *mut c_void);
    vkGetPhysicalDeviceQueueFamilyProperties2(*mut c_void, *mut u32, *mut c_void);
}
