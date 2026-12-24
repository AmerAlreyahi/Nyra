// SPDX-License-Identifier: GPL-3.0-or-later
//! What is dropped on the window (docs/specs/player-features.md AC-PF-12): files, and links dragged from a
//! browser. winit takes files alone, on every system, and refuses the rest while it is still in the air.
//!
//! On Windows this takes winit's place as the window's drop target. Elsewhere winit's stays.
// ponytail: links on Windows only. X11 and macOS need winit itself changed (its `text/uri-list` reader
// refuses anything but `file://`, its pasteboard asks for file names alone), Wayland has no drops in winit
// 0.30 at all: vendor winit, or its next version, when a Linux or Mac user asks.
use std::path::PathBuf;

/// What the window is told, on its own thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// Something Nyra takes is held over the window, or no longer.
    Over(Option<Held>),
    File(PathBuf),
    Link(String),
}

/// What is held over the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// The first file, and how many there are.
    Files(PathBuf, usize),
    Link(String),
}

/// Links can be dropped here.
pub const LINKS: bool = cfg!(windows);

/// The link in a drag's text, if that is what it is: one address, written whole. (A browser puts the
/// page's title on a second line in some formats.)
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn link_of(text: &str) -> Option<String> {
    let first = text.trim_start_matches('\u{feff}').lines().next()?.trim();
    first
        .contains("://")
        .then(|| lucidra_core::film::link(first))
        .flatten()
}

#[cfg(windows)]
pub use windows_impl::install;

#[cfg(windows)]
mod windows_impl {
    use std::cell::Cell;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;

    use windows::Win32::Foundation::{HGLOBAL, HWND, POINTL};
    use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::{
        DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget,
        IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
    };
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    use windows::core::{Ref, Result, implement, w};

    use super::{Dropped, Held, link_of};

    const CF_UNICODETEXT: u16 = 13;
    const CF_HDROP: u16 = 15;
    /// A longer text is no address.
    const LONGEST: usize = 64 << 10;

    #[implement(IDropTarget)]
    pub(super) struct Target {
        tell: fn(Dropped),
        effect: Cell<DROPEFFECT>,
    }

    /// Makes Nyra's the drop target of the window (its own thread, where winit has set up OLE).
    pub fn install(hwnd: isize, tell: fn(Dropped)) -> bool {
        let window = HWND(hwnd as *mut _);
        // SAFETY: the caller's live window, on its own thread; `RevokeDragDrop` drops winit's target (it
        // keeps a reference of its own), and ours is kept by the system until the window is gone.
        unsafe {
            let _ = RevokeDragDrop(window);
            RegisterDragDrop(window, &target(tell)).is_ok()
        }
    }

    pub(super) fn target(tell: fn(Dropped)) -> IDropTarget {
        Target {
            tell,
            effect: Cell::new(DROPEFFECT_NONE),
        }
        .into()
    }

    /// The data in the format `cf`, handed to `read` as bytes.
    fn data<T>(from: &IDataObject, cf: u16, read: impl FnOnce(HGLOBAL, &[u8]) -> T) -> Option<T> {
        let ask = FORMATETC {
            cfFormat: cf,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        // SAFETY: a filled FORMATETC; the medium is ours until it is released below, once, and its memory
        // is only read while it is locked, no further than its size.
        unsafe {
            let mut medium = from.GetData(&ask).ok()?;
            let memory = medium.u.hGlobal;
            let at = GlobalLock(memory).cast::<u8>();
            let got = (!at.is_null()).then(|| {
                let bytes = std::slice::from_raw_parts(at, GlobalSize(memory));
                let got = read(memory, bytes);
                let _ = GlobalUnlock(memory);
                got
            });
            ReleaseStgMedium(&mut medium);
            got
        }
    }

    fn files(from: &IDataObject) -> Vec<PathBuf> {
        data(from, CF_HDROP, |memory, _| {
            let drop = HDROP(memory.0);
            // SAFETY: CF_HDROP's memory is an HDROP; each name is asked for its length first.
            unsafe {
                (0..DragQueryFileW(drop, u32::MAX, None))
                    .map(|i| {
                        let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                        let n = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                        PathBuf::from(OsString::from_wide(&name[..n]))
                    })
                    .collect()
            }
        })
        .unwrap_or_default()
    }

    fn link(from: &IDataObject) -> Option<String> {
        // SAFETY: a NUL-ended name; registering it again gives the same number.
        let url = unsafe { RegisterClipboardFormatW(w!("UniformResourceLocatorW")) } as u16;
        [url, CF_UNICODETEXT].into_iter().find_map(|cf| {
            let text = data(from, cf, |_, bytes| {
                let units = bytes[..bytes.len().min(LONGEST)].as_chunks::<2>().0;
                let units: Vec<u16> = (units.iter())
                    .map(|b| u16::from_ne_bytes(*b))
                    .take_while(|u| *u != 0)
                    .collect();
                String::from_utf16_lossy(&units)
            });
            link_of(&text?)
        })
    }

    impl IDropTarget_Impl for Target_Impl {
        fn DragEnter(
            &self,
            from: Ref<'_, IDataObject>,
            _: MODIFIERKEYS_FLAGS,
            _: &POINTL,
            effect: *mut DROPEFFECT,
        ) -> Result<()> {
            let from = from.ok()?;
            let files = files(from);
            let held = match files.first() {
                Some(first) => Some(Held::Files(first.clone(), files.len())),
                None => link(from).map(Held::Link),
            };
            // SAFETY: the system's in-out effect: what the source allows, then what a drop would do.
            unsafe {
                // (a browser allows a link to be linked, not always copied)
                let allowed = *effect;
                self.effect.set(match held {
                    None => DROPEFFECT_NONE,
                    Some(_) if (allowed.0 & DROPEFFECT_COPY.0) == 0 => DROPEFFECT_LINK,
                    Some(_) => DROPEFFECT_COPY,
                });
                *effect = self.effect.get();
            }
            if held.is_some() {
                (self.tell)(Dropped::Over(held));
            }
            Ok(())
        }

        fn DragOver(
            &self,
            _: MODIFIERKEYS_FLAGS,
            _: &POINTL,
            effect: *mut DROPEFFECT,
        ) -> Result<()> {
            // SAFETY: as in `DragEnter`.
            unsafe { *effect = self.effect.get() };
            Ok(())
        }

        fn DragLeave(&self) -> Result<()> {
            if self.effect.replace(DROPEFFECT_NONE) != DROPEFFECT_NONE {
                (self.tell)(Dropped::Over(None));
            }
            Ok(())
        }

        fn Drop(
            &self,
            from: Ref<'_, IDataObject>,
            _: MODIFIERKEYS_FLAGS,
            _: &POINTL,
            effect: *mut DROPEFFECT,
        ) -> Result<()> {
            let from = from.ok()?;
            // SAFETY: as in `DragEnter`.
            unsafe { *effect = self.effect.replace(DROPEFFECT_NONE) };
            (self.tell)(Dropped::Over(None));
            let files = files(from);
            // (a picture dragged from a page can be both: the file is the thing itself)
            match files.is_empty() {
                true => link(from)
                    .map(Dropped::Link)
                    .into_iter()
                    .for_each(self.tell),
                false => files.into_iter().map(Dropped::File).for_each(self.tell),
            }
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "dropped_tests.rs"]
mod tests;
