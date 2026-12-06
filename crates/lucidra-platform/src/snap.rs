// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows 11's snap-layout flyout on Lucidra's own maximise button (ADR 0009).
//!
//! Windows shows the flyout when the pointer rests on what the window reports as its maximise
//! button: `WM_NCHITTEST` answering `HTMAXBUTTON`. winit (iced's window layer) answers
//! `HTCLIENT` for an undecorated window, so the window procedure is subclassed here (no iced or
//! winit patch): over the maximise button's rectangle it answers `HTMAXBUTTON`. The button's
//! presses then arrive as non-client messages, which this module turns into the maximise /
//! restore itself (the system's caption tracking is never entered), and the pointer's coming and
//! going into [`hot`] changes, so the app can draw the button's hover (the client area sees the
//! pointer leave while it is on a non-client part).
//!
//! The rectangle is computed here from the client size, the window's DPI and the bar's layout
//! ([`Geometry`], set by the app), so no per-frame call crosses from the app.
//! Elsewhere (macOS, Linux) everything is a no-op.
use std::sync::atomic::{AtomicBool, Ordering};

/// Where the maximise button is, in logical px of the window (the app's layout constants).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    /// From the window's end edge (right in LTR, left in RTL) to the close button.
    pub end_inset: f32,
    /// One window button, width and height.
    pub button: (f32, f32),
    /// Between two window buttons.
    pub gap: f32,
    /// The title bar's height (the buttons are centred in it).
    pub bar: f32,
    /// Added to `end_inset` and the bar's top while not maximised (the window's rim).
    pub rim: f32,
}

impl Geometry {
    /// The maximise button in physical client px: (left, top, right, bottom), for a client
    /// `width` px wide at `scale`, `rtl` or not, `maximised` or not.
    pub fn maximise_rect(&self, width: f32, scale: f32, rtl: bool, maximised: bool) -> [f32; 4] {
        let rim = if maximised { 0.0 } else { self.rim };
        let (w, h) = self.button;
        // the close button is outermost, maximise next to it
        let from_end = self.end_inset + rim + w + self.gap;
        let (left, right) = match rtl {
            false => (width / scale - from_end - w, width / scale - from_end),
            true => (from_end, from_end + w),
        };
        let top = rim + (self.bar - h) / 2.0;
        [left, top, right, top + h].map(|v| v * scale)
    }
}

static RTL: AtomicBool = AtomicBool::new(false);
static HOT: AtomicBool = AtomicBool::new(false);

/// The UI's direction (the window buttons are mirrored in RTL).
pub fn set_rtl(rtl: bool) {
    RTL.store(rtl, Ordering::Relaxed);
}

/// The pointer rests on the maximise button (it is a non-client part to the OS then).
pub fn hot() -> bool {
    HOT.load(Ordering::Relaxed)
}

/// Starts answering `HTMAXBUTTON` over the maximise button of the window `hwnd` (a Win32
/// `HWND`, from `raw-window-handle`), calling `changed` (on the window's thread) whenever
/// [`hot`] changes. Call once, on the window's thread. Elsewhere: nothing.
#[allow(unused_variables)]
pub fn install(hwnd: isize, geometry: Geometry, changed: fn()) {
    #[cfg(windows)]
    windows::install(hwnd, geometry, changed);
}

#[cfg(windows)]
mod windows {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicIsize, Ordering};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, GWLP_WNDPROC, GetClientRect, HTMAXBUTTON, IsZoomed, SW_MAXIMIZE,
        SW_RESTORE, SetWindowLongPtrW, ShowWindow, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
        WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WNDPROC,
    };

    use super::{Geometry, HOT, RTL};

    /// winit's window procedure (what every other message goes to).
    static PREVIOUS: AtomicIsize = AtomicIsize::new(0);
    static SETUP: OnceLock<(Geometry, fn())> = OnceLock::new();

    pub fn install(hwnd: isize, geometry: Geometry, changed: fn()) {
        if SETUP.set((geometry, changed)).is_err() {
            return; // one window, once
        }
        // SAFETY: `hwnd` is the live window of this thread; the previous procedure is kept and
        // every message `proc` does not answer goes to it.
        let previous =
            unsafe { SetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC, proc as *const () as isize) };
        PREVIOUS.store(previous, Ordering::Release);
    }

    fn previous() -> WNDPROC {
        // SAFETY: the value SetWindowLongPtrW returned: winit's procedure (non-null) or 0 (None).
        unsafe { std::mem::transmute::<isize, WNDPROC>(PREVIOUS.load(Ordering::Acquire)) }
    }

    /// The pointer at `lparam` (screen px) is on the maximise button.
    fn on_maximise(hwnd: HWND, lparam: LPARAM) -> bool {
        let Some((geometry, _)) = SETUP.get() else {
            return false;
        };
        let mut p = POINT {
            x: (lparam & 0xffff) as i16 as i32,
            y: ((lparam >> 16) & 0xffff) as i16 as i32,
        };
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: out-params on the live window.
        let (dpi, zoomed) = unsafe {
            ScreenToClient(hwnd, &mut p);
            GetClientRect(hwnd, &mut client);
            (GetDpiForWindow(hwnd), IsZoomed(hwnd) != 0)
        };
        let scale = dpi.max(1) as f32 / 96.0;
        let [l, t, r, b] = geometry.maximise_rect(
            (client.right - client.left) as f32,
            scale,
            RTL.load(std::sync::atomic::Ordering::Relaxed),
            zoomed,
        );
        let (x, y) = (p.x as f32, p.y as f32);
        x >= l && x < r && y >= t && y < b
    }

    fn set_hot(hwnd: HWND, hot: bool) {
        if HOT.swap(hot, Ordering::Relaxed) == hot {
            return;
        }
        if hot {
            // the pointer leaving the non-client button: WM_NCMOUSELEAVE
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: a filled TRACKMOUSEEVENT for the live window.
            unsafe { TrackMouseEvent(&mut track) };
        }
        if let Some((_, changed)) = SETUP.get() {
            changed();
        }
    }

    unsafe extern "system" fn proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ours = wparam == HTMAXBUTTON as WPARAM;
        match msg {
            WM_NCHITTEST if on_maximise(hwnd, lparam) => return HTMAXBUTTON as LRESULT,
            WM_NCMOUSEMOVE => set_hot(hwnd, ours),
            WM_NCMOUSELEAVE => set_hot(hwnd, false),
            // the system's caption tracking is never entered: the press is ours
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if ours => return 0,
            WM_NCLBUTTONUP if ours => {
                // SAFETY: plain calls on the live window.
                unsafe {
                    let zoomed = IsZoomed(hwnd) != 0;
                    ShowWindow(hwnd, if zoomed { SW_RESTORE } else { SW_MAXIMIZE });
                }
                return 0;
            }
            _ => {}
        }
        // SAFETY: winit's own procedure, with the message as it came.
        unsafe { CallWindowProcW(previous(), hwnd, msg, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Geometry = Geometry {
        end_inset: 8.0,
        button: (40.0, 32.0),
        gap: 2.0,
        bar: 48.0,
        rim: 1.0,
    };

    #[test]
    fn the_maximise_button_is_next_to_close_at_the_end_side() {
        // 1280 wide at 100 %: close 1231..1271, maximise 1189..1229, both 9..41 tall
        assert_eq!(
            BAR.maximise_rect(1280.0, 1.0, false, false),
            [1189.0, 9.0, 1229.0, 41.0]
        );
        // maximised: no rim
        assert_eq!(
            BAR.maximise_rect(1280.0, 1.0, false, true),
            [1190.0, 8.0, 1230.0, 40.0]
        );
        // RTL: mirrored to the left
        assert_eq!(
            BAR.maximise_rect(1280.0, 1.0, true, false),
            [51.0, 9.0, 91.0, 41.0]
        );
        // 150 %: the same logical place in physical px
        assert_eq!(
            BAR.maximise_rect(1920.0, 1.5, false, false),
            [1783.5, 13.5, 1843.5, 61.5]
        );
    }
}
