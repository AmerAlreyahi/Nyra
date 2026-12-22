// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows: `GetSystemPowerStatus().SystemStatusFlag` for the value (the battery saver, on 11 the
//! Energy saver) and `PowerSettingRegisterNotification(GUID_POWER_SAVING_STATUS)` with
//! `DEVICE_NOTIFY_CALLBACK` for the changes: the OS threadpool calls us with the new DWORD; no
//! window, no message loop, no thread of ours.
// ponytail: only `GUID_POWER_SAVING_STATUS` is registered (ADR 0025): if the owner's Windows 11
// shows Energy saver on AC does not fire it, register `GUID_ENERGY_SAVER_STATUS` too; a change
// while asleep arrives as the notification after resume.
use std::ffi::c_void;
use std::mem::zeroed;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetSystemPowerStatus, POWERBROADCAST_SETTING,
    PowerSettingRegisterNotification, PowerSettingUnregisterNotification, SYSTEM_POWER_STATUS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_POWERSETTINGCHANGE};
use windows_sys::core::GUID;

use super::Report;

/// `GUID_POWER_SAVING_STATUS` {E00958C0-C213-4ACE-AC77-FECCED2EEEA5}: a DWORD, 1 while the
/// battery / Energy saver is on.
const POWER_SAVING_STATUS: GUID = GUID::from_u128(0xe00958c0_c213_4ace_ac77_fecced2eeea5);

/// The OS registration and what its callback points at; dropping unregisters first (the call
/// waits for a callback in flight), then frees the report.
pub struct Registration {
    handle: *mut c_void,
    report: *mut Report,
    // (the OS copies these at registration; kept for as long as it is registered anyway)
    _params: Box<DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS>,
}

// SAFETY: the raw pointers are the OS handle and a leaked `Box<Report>` (`Send + Sync`) that only
// `Drop` frees; nothing is thread-bound.
unsafe impl Send for Registration {}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: `handle` came from a successful registration; the report is freed only after
        // the OS says no callback can run any more.
        unsafe {
            PowerSettingUnregisterNotification(self.handle as isize);
            drop(Box::from_raw(self.report));
        }
    }
}

/// The saver value in a notification's data: a DWORD, non-zero while on; anything shorter is not
/// ours to read.
pub(super) fn from_data(data: &[u8]) -> Option<bool> {
    let dword: [u8; 4] = data.get(..4)?.try_into().ok()?;
    Some(u32::from_ne_bytes(dword) != 0)
}

pub fn now() -> Option<bool> {
    // SAFETY: a zeroed plain struct the call fills in.
    let mut status: SYSTEM_POWER_STATUS = unsafe { zeroed() };
    (unsafe { GetSystemPowerStatus(&mut status) } != 0).then_some(status.SystemStatusFlag != 0)
}

/// A system battery (a laptop): `BatteryFlag` 128 is "no system battery", 255 "unknown".
pub fn has_battery() -> Option<bool> {
    // SAFETY: a zeroed plain struct the call fills in.
    let mut status: SYSTEM_POWER_STATUS = unsafe { zeroed() };
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 || status.BatteryFlag == 255 {
        return None;
    }
    Some(status.BatteryFlag != 128)
}

unsafe extern "system" fn callback(
    context: *const c_void,
    kind: u32,
    setting: *const c_void,
) -> u32 {
    if kind != PBT_POWERSETTINGCHANGE || context.is_null() || setting.is_null() {
        return 0;
    }
    // SAFETY: `context` is the leaked report, alive until `Registration::drop` unregistered;
    // `setting` is a `POWERBROADCAST_SETTING` followed by `DataLength` bytes.
    let (report, data) = unsafe {
        let s = setting as *const POWERBROADCAST_SETTING;
        let data = std::slice::from_raw_parts(
            std::ptr::addr_of!((*s).Data) as *const u8,
            (*s).DataLength as usize,
        );
        (&*(context as *const Report), data)
    };
    if let Some(on) = from_data(data) {
        report.push(on);
    }
    0
}

pub fn register(report: Report) -> Option<Registration> {
    let report = Box::into_raw(Box::new(report));
    let mut params = Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(callback),
        Context: report.cast(),
    });
    let mut handle: *mut c_void = std::ptr::null_mut();
    // SAFETY: `params` outlives the call; with DEVICE_NOTIFY_CALLBACK the "recipient" is a
    // pointer to it.
    let err = unsafe {
        PowerSettingRegisterNotification(
            &POWER_SAVING_STATUS,
            DEVICE_NOTIFY_CALLBACK,
            std::ptr::from_mut(&mut *params) as isize,
            &mut handle,
        )
    };
    if err != ERROR_SUCCESS || handle.is_null() {
        // SAFETY: nothing was registered, so nothing else holds the report.
        drop(unsafe { Box::from_raw(report) });
        return None;
    }
    // (the first value, whether or not the OS calls us at registration)
    if let Some(on) = now() {
        // SAFETY: just made, freed only by `Drop`.
        unsafe { &*report }.push(on);
    }
    Some(Registration {
        handle,
        report,
        _params: params,
    })
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
