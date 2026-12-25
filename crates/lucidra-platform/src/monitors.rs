// SPDX-License-Identifier: GPL-3.0-or-later
//! The monitors' work areas before the window exists (`lucidra_core::placement`).
//!
//! Windows lists them (Win32, < 1 ms, no window needed). Elsewhere the list is empty and the
//! window opens where it was (the toolkit centres a first run):
// ponytail: Windows only. macOS keeps windows on a screen itself; X11 window managers mostly do;
// Wayland ignores positions. List them with NSScreen / XRandR if an owner test shows a case.
use lucidra_core::placement::Monitor;

/// The monitors, in the logical px the window position is given in (empty: not known here).
pub fn work_areas() -> Vec<Monitor> {
    #[cfg(windows)]
    return windows::work_areas();
    #[cfg(not(windows))]
    Vec::new()
}

/// The scale those logical px are at: the primary monitor's (`None`: not known here).
pub fn scale() -> Option<f32> {
    #[cfg(windows)]
    return windows::scale(&windows::raw());
    #[cfg(not(windows))]
    None
}

#[cfg(windows)]
mod windows {
    use lucidra_core::placement::{Monitor, Rect};
    use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
        SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

    /// One monitor as Win32 gives it: physical px and its scale.
    pub struct Raw {
        work: RECT,
        screen: RECT,
        scale: f32,
        primary: bool,
    }

    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the `Vec<Raw>` `work_areas` passed, alive for the whole enumeration.
        let out = unsafe { &mut *(out as *mut Vec<Raw>) };
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        // SAFETY: `info` is a MONITORINFO with its size set.
        if unsafe { GetMonitorInfoW(m, &mut info) } == 0 {
            return 1; // skip it, go on
        }
        let (mut dpi, mut dpi_y) = (96u32, 96u32);
        // SAFETY: two out-params; a failure leaves 96 (100 %).
        let _ = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) };
        out.push(Raw {
            work: info.rcWork,
            screen: info.rcMonitor,
            scale: dpi.max(1) as f32 / 96.0,
            primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
        1
    }

    pub fn raw() -> Vec<Raw> {
        // Per-monitor DPI aware first (winit asks the same when its event loop starts; a second
        // ask fails harmlessly), so Win32 reports real pixels, not 96-DPI virtual ones.
        // SAFETY: a process-wide setting with no pointers.
        let _ =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let mut raw: Vec<Raw> = Vec::new();
        // SAFETY: `each` only writes to `raw`, which outlives the call.
        unsafe {
            EnumDisplayMonitors(
                0,
                std::ptr::null(),
                Some(each),
                &mut raw as *mut _ as LPARAM,
            )
        };
        raw
    }

    pub fn scale(raw: &[Raw]) -> Option<f32> {
        let primary = raw.iter().find(|r| r.primary).or(raw.first());
        primary.map(|r| r.scale)
    }

    pub fn work_areas() -> Vec<Monitor> {
        let raw = raw();
        // winit turns the logical position into pixels at the scale of the monitor the window
        // is created on: the primary one. One space for every monitor, then:
        // ponytail: mixed-DPI desktops place a window on a non-primary monitor off by the scale
        // ratio (it is still clamped onto a screen); store physical positions if it shows.
        let scale = scale(&raw).unwrap_or(1.0);
        raw.iter()
            .map(|r| Monitor {
                work: Rect::new(
                    r.work.left as f32 / scale,
                    r.work.top as f32 / scale,
                    (r.work.right - r.work.left) as f32 / scale,
                    (r.work.bottom - r.work.top) as f32 / scale,
                ),
                screen: (
                    (r.screen.right - r.screen.left) as f32 / scale,
                    (r.screen.bottom - r.screen.top) as f32 / scale,
                ),
                primary: r.primary,
            })
            .collect()
    }
}
