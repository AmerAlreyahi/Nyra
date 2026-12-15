// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows (AC-WP-3): `IDesktopWallpaper`, the shell's own per-monitor wallpaper interface (COM,
//! on the calling worker thread). Fill position. The OS keeps the setting itself; Lucidra only
//! points it at its copy.
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{DWPOS_FILL, DesktopWallpaper, IDesktopWallpaper};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::{Desktop, Failure, Previous, Resolved, Scope, Screen, Spot, Target, pick};

#[derive(Debug)]
pub struct Windows;

/// COM on this thread for as long as it lives (the interface must be dropped first: declare it
/// after this).
struct Com(bool);

impl Com {
    fn init() -> Com {
        // SAFETY: no reserved pointer; plain flags. (An error such as RPC_E_CHANGED_MODE: COM is
        // already up in another mode on this thread; it is used as it is and not torn down here.)
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: paired with the successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn failed(e: windows::core::Error) -> Failure {
    Failure::Failed(e.to_string())
}

/// A string COM allocated, as a `String`; the allocation is freed.
fn take(p: PWSTR) -> String {
    // SAFETY: `p` came from the shell: NUL-terminated, allocated with CoTaskMemAlloc.
    let s = unsafe { p.to_string() }.unwrap_or_default();
    // SAFETY: freed once, here.
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

/// Runs `f` with the desktop wallpaper object.
fn with<R>(f: impl FnOnce(&IDesktopWallpaper) -> Result<R, Failure>) -> Result<R, Failure> {
    let _com = Com::init();
    // SAFETY: the class and interface are the shell's own; COM is up on this thread.
    let wp: IDesktopWallpaper =
        unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }.map_err(failed)?;
    f(&wp)
}

/// A monitor's rectangle in the desktop's px: left, top, right, bottom.
type Rect = (i32, i32, i32, i32);

/// Every monitor's id and rectangle.
fn monitors(wp: &IDesktopWallpaper) -> Result<Vec<(String, Rect)>, Failure> {
    // SAFETY: plain calls on a live interface.
    let n = unsafe { wp.GetMonitorDevicePathCount() }.map_err(failed)?;
    let mut out = Vec::new();
    for i in 0..n {
        // SAFETY: as above; `take` frees the id.
        let id = take(unsafe { wp.GetMonitorDevicePathAt(i) }.map_err(failed)?);
        // (a monitor that has no rectangle is not one the user sees: skipped)
        // SAFETY: `id` outlives the call.
        let rect = unsafe { wp.GetMonitorRECT(&HSTRING::from(&id)) };
        if let Ok(r) = rect {
            out.push((id, (r.left, r.top, r.right, r.bottom)));
        }
    }
    Ok(out)
}

fn picture_of(wp: &IDesktopWallpaper, id: &str) -> Option<PathBuf> {
    // SAFETY: `id` outlives the call.
    let p = take(unsafe { wp.GetWallpaper(&HSTRING::from(id)) }.ok()?);
    // (empty: a slideshow, a solid colour or none: nothing to give back)
    (!p.is_empty()).then(|| PathBuf::from(p))
}

impl Desktop for Windows {
    fn resolve(&self, scope: Scope, at: Spot) -> Result<Resolved, Failure> {
        with(|wp| {
            let screens: Vec<Screen> = monitors(wp)?
                .into_iter()
                .map(|(id, r)| Screen {
                    id,
                    rect: (
                        f64::from(r.0),
                        f64::from(r.1),
                        f64::from(r.2),
                        f64::from(r.3),
                    ),
                    px: ((r.2 - r.0).max(1) as u32, (r.3 - r.1).max(1) as u32),
                })
                .collect();
            pick(&screens, at, scope)
        })
    }

    fn previous(&self, target: &Target) -> Option<Previous> {
        with(|wp| {
            let ids: Vec<String> = match target {
                Target::Screen(id) => vec![id.clone()],
                Target::All => monitors(wp)?.into_iter().map(|(id, _)| id).collect(),
            };
            ids.into_iter()
                .map(|id| picture_of(wp, &id).map(|p| (Target::Screen(id), p)))
                .collect::<Option<Vec<_>>>()
                .ok_or(Failure::Missing)
        })
        .ok()
    }

    fn set(&self, target: &Target, picture: &Path) -> Result<(), Failure> {
        with(|wp| {
            let file = HSTRING::from(picture.as_os_str());
            // SAFETY: both strings outlive the calls; a null monitor id means every monitor.
            unsafe {
                match target {
                    Target::All => wp.SetWallpaper(PCWSTR::null(), &file),
                    Target::Screen(id) => wp.SetWallpaper(&HSTRING::from(id), &file),
                }
                .map_err(failed)?;
                wp.SetPosition(DWPOS_FILL).map_err(failed)
            }
        })
    }

    fn in_use(&self) -> Option<Vec<PathBuf>> {
        // (every monitor the shell lists, with or without a rectangle: a detached monitor may
        // still hold a copy; any COM error means "unknown", never "nothing")
        with(|wp| {
            // SAFETY: a plain call on a live interface (COM is up on this thread: `with`); it takes
            // no pointer and writes nothing of ours.
            let n = unsafe { wp.GetMonitorDevicePathCount() }.map_err(failed)?;
            let mut out = Vec::new();
            for i in 0..n {
                // SAFETY: plain calls on a live interface; `take` frees the id.
                let id = take(unsafe { wp.GetMonitorDevicePathAt(i) }.map_err(failed)?);
                // SAFETY: `id` outlives the call.
                let got = unsafe { wp.GetWallpaper(&HSTRING::from(&id)) }.map_err(failed)?;
                let path = take(got);
                if !path.is_empty() {
                    out.push(PathBuf::from(path));
                }
            }
            Ok(out)
        })
        .ok()
    }
}
