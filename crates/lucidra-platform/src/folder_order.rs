// SPDX-License-Identifier: GPL-3.0-or-later
//! The order the OS's file manager shows a folder in (docs/specs/image-viewer.md AC-VIEW-2), so
//! that ← / → in the Viewer step through a folder as its window does. Blocking: a worker thread's.
//!
//! - Windows: the open Explorer window (or tab) on that folder is asked for its files as it lists
//!   them: whatever its sort, groups or filter. No window on the folder: not known.
//! - Linux with GNOME: what Files keeps for the folder (`metadata::nautilus-icon-view-sort-by`),
//!   else its default. Files tells no one its list, so Nyra sorts by the same rule itself: the
//!   same but for names its collation puts elsewhere, and types, which it sorts by their
//!   translated names.
//! - macOS and the other desktops: not known (`None`: by name).
// ponytail: Finder's sort is in the folder's .DS_Store, an undocumented format, or behind an
// Automation permission prompt; Dolphin's is in its own files. Add them when someone there asks.
use std::path::Path;

use lucidra_core::folder_order::Order;

/// How the file manager shows `dir`; `opened` is the file the user opened from it, if any (two
/// windows may show one folder in two orders: the one it is chosen in counts). `None`: not known.
pub fn of(dir: &Path, opened: Option<&Path>) -> Option<Order> {
    imp::of(dir, opened)
}

/// GNOME Files' rules, read from what its two tools print.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod gnome {
    use lucidra_core::folder_order::{Key, Order};

    /// Files' name for a sort: the attribute it keeps for a folder, or its setting's word.
    fn key(name: &str) -> Option<Key> {
        Some(match name {
            "name" => Key::Name,
            "size" => Key::Size,
            "type" => Key::Type,
            "date_modified" | "date_modified_with_time" | "mtime" => Key::Modified,
            "date_accessed" | "atime" => Key::Accessed,
            "date_created" | "btime" => Key::Created,
            _ => return None,
        })
    }

    /// The default of its settings (`'name'`, `false`), or what it gives Downloads: newest first.
    pub fn default(sort: &str, reversed: &str, downloads: bool) -> (Key, bool) {
        match downloads {
            true => (Key::Modified, true),
            false => {
                let sort = sort.trim().trim_matches('\'');
                (key(sort).unwrap_or(Key::Name), reversed.trim() == "true")
            }
        }
    }

    /// The folder's own words in `info` (`gio info -a metadata::…`), else `default`.
    pub fn order(info: &str, default: (Key, bool)) -> Order {
        let kept = |name: &str| {
            let line = |l: &str| Some(l.trim().strip_prefix(name)?.strip_prefix(": ")?.to_string());
            info.lines().find_map(line)
        };
        let sort = kept("metadata::nautilus-icon-view-sort-by");
        let reversed = kept("metadata::nautilus-icon-view-sort-reversed");
        Order::By {
            // (a sort Nyra has no like of, by stars: by name)
            key: sort.map_or(default.0, |s| key(s.trim()).unwrap_or(Key::Name)),
            reversed: reversed.map_or(default.1, |r| r.trim() == "true"),
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::wallpaper::ask;

    const FILES: &str = "org.gnome.nautilus.preferences";

    /// Whether the desktop's file manager is Files (GNOME, and Ubuntu's and Pop's GNOME).
    pub(super) fn is_gnome(desktop: &str) -> bool {
        desktop.split(':').any(|d| d.eq_ignore_ascii_case("gnome"))
    }

    pub fn of(dir: &Path, _: Option<&Path>) -> Option<Order> {
        if !is_gnome(&std::env::var("XDG_CURRENT_DESKTOP").ok()?) {
            return None;
        }
        // (no such settings: Files is not installed)
        let sort = ask("gsettings", &["get", FILES, "default-sort-order"])?;
        let reversed = ask(
            "gsettings",
            &["get", FILES, "default-sort-in-reverse-order"],
        );
        let downloads = lucidra_core::folders::downloads().is_some_and(|d| d == dir);
        let default = gnome::default(&sort, &reversed.unwrap_or_default(), downloads);
        // (one argument, never read as an option or an address: the whole path)
        let dir = std::path::absolute(dir).ok()?;
        let info = ask("gio", &["info", "-a", "metadata::*", dir.to_str()?]);
        Some(gnome::order(&info.unwrap_or_default(), default))
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize, IServiceProvider,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        FVM_LIST, GPFIDL_DEFAULT, IFolderView, IFolderView2, ILCombine, IPersistFolder2,
        IShellBrowser, IShellItemArray, IShellWindows, SHGetPathFromIDListEx, SID_STopLevelBrowser,
        SIGDN_FILESYSPATH, SVGIO_ALLVIEW, SVGIO_FLAG_VIEWORDER, ShellWindows,
    };
    use windows_core::Interface;

    /// Explorer answers each file in some 50 µs; one that hangs is not waited for.
    const DEADLINE: Duration = Duration::from_secs(5);

    /// An item list of the shell's, freed with it.
    struct Id(*mut ITEMIDLIST);

    impl Drop for Id {
        fn drop(&mut self) {
            // SAFETY: the shell allocated it for us with the COM allocator; freed once.
            unsafe { CoTaskMemFree(Some(self.0.cast_const().cast())) };
        }
    }

    impl Id {
        /// The path it names (`None`: not a file or folder on a disk).
        fn path(&self, room: &mut [u16]) -> Option<PathBuf> {
            // SAFETY: the list is the shell's own and `room` tells its length.
            let named = unsafe { SHGetPathFromIDListEx(self.0, room, GPFIDL_DEFAULT) };
            if !named.as_bool() {
                return None;
            }
            let end = room.iter().position(|c| *c == 0)?;
            Some(OsString::from_wide(&room[..end]).into())
        }
    }

    /// One folder on two paths (`C:\Pics` and `c:\pics\`, a link to it).
    fn same(a: &Path, b: &Path) -> bool {
        let lower = |p: &Path| p.components().as_path().as_os_str().to_ascii_lowercase();
        lower(a) == lower(b)
            || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
    }

    pub fn of(dir: &Path, opened: Option<&Path>) -> Option<Order> {
        // SAFETY: plain flags; torn down below only when this call set it up.
        let ours = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let names = listed(dir, opened);
        if ours {
            // SAFETY: paired with the successful CoInitializeEx above, its objects gone.
            unsafe { CoUninitialize() };
        }
        names.map(Order::Shown)
    }

    /// The names of the folder's window, in its order.
    fn listed(dir: &Path, opened: Option<&Path>) -> Option<Vec<OsString>> {
        let end = Instant::now() + DEADLINE;
        let mut room = vec![0u16; 32_768];
        // SAFETY: the class and interface are the shell's own; COM is up on this thread.
        let windows: IShellWindows =
            unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL) }.ok()?;
        // SAFETY: a call without arguments on a live object.
        let count = unsafe { windows.Count() }.ok()?;
        let mut found: Option<(IFolderView, Id)> = None;
        for i in 0..count {
            let Some((view, folder)) = window(&windows, i) else {
                continue;
            };
            if !folder.path(&mut room).is_some_and(|p| same(&p, dir)) {
                continue;
            }
            let chosen = opened.is_some_and(|f| {
                let name = focused(&view, &folder, &mut room);
                name.is_some_and(|n| n.file_name() == f.file_name())
            });
            if chosen || found.is_none() {
                found = Some((view, folder));
            }
            if chosen || Instant::now() > end {
                break;
            }
        }
        let (view, folder) = found?;
        let grouped = grouped(&view);
        // SAFETY: plain flags on a live object.
        let count = unsafe { view.ItemCount(SVGIO_ALLVIEW) }.ok()?;
        let mut files = Vec::with_capacity(usize::try_from(count).ok()?);
        for i in 0..count {
            if Instant::now() > end {
                return None;
            }
            // SAFETY: a live object; the list is ours to free (`Id`).
            let Ok(child) = (unsafe { view.Item(i) }).map(Id) else {
                continue;
            };
            if let Some(path) = path(&folder, &child, &mut room) {
                // SAFETY: a live object and a list that outlives the call.
                let at = || unsafe { view.GetItemPosition(child.0) }.ok();
                let at = grouped.then(at).flatten().map(|p| (p.y, p.x));
                files.push((at, path.file_name()?.to_owned()));
            }
        }
        // (the items are numbered by the sort alone: a window in groups is read by where it
        // draws them, or as it lists them where it does not say)
        if grouped
            && !by_place(&view, &mut files)
            && let Some(names) = view_order(&view, end)
        {
            return Some(names);
        }
        (!files.is_empty()).then(|| files.into_iter().map(|(_, name)| name).collect())
    }

    /// Whether the window shows its files in groups.
    fn grouped(view: &IFolderView) -> bool {
        let mut key = PROPERTYKEY::default();
        view.cast::<IFolderView2>().is_ok_and(|v| {
            // SAFETY: a live object and a key that outlives the call.
            unsafe { v.GetGroupBy(&raw mut key, None) }.is_ok()
        }) && key != PROPERTYKEY::default()
    }

    /// `files` from the top down, each row from its start; `false` when the window does not tell
    /// each one's own place, or fills columns (List).
    fn by_place(view: &IFolderView, files: &mut [(Option<(i32, i32)>, OsString)]) -> bool {
        // SAFETY: a call without arguments on a live object.
        let mode = unsafe { view.GetCurrentViewMode() };
        let places: std::collections::HashSet<_> = files.iter().filter_map(|(at, _)| *at).collect();
        let told = places.len() == files.len() && mode.is_ok_and(|m| m.cast_signed() != FVM_LIST.0);
        if told {
            files.sort_by_key(|(at, _)| *at);
        }
        told
    }

    /// The names in the order the window says it shows them.
    fn view_order(view: &IFolderView, end: Instant) -> Option<Vec<OsString>> {
        // SAFETY: each call is on an object the one before gave; the names are the shell's own,
        // ended by a zero, and freed once with the COM allocator.
        unsafe {
            let all: IShellItemArray = view.Items(SVGIO_ALLVIEW | SVGIO_FLAG_VIEWORDER).ok()?;
            let mut names = Vec::new();
            for i in 0..all.GetCount().ok()? {
                if Instant::now() > end {
                    return None;
                }
                // (not on a disk: no name here)
                let Ok(name) = all
                    .GetItemAt(i)
                    .and_then(|f| f.GetDisplayName(SIGDN_FILESYSPATH))
                else {
                    continue;
                };
                let path = PathBuf::from(OsString::from_wide(name.as_wide()));
                CoTaskMemFree(Some(name.0.cast_const().cast()));
                names.push(path.file_name()?.to_owned());
            }
            (!names.is_empty()).then_some(names)
        }
    }

    /// The view of Explorer's window `i` and the folder it is on.
    fn window(windows: &IShellWindows, i: i32) -> Option<(IFolderView, Id)> {
        // SAFETY: each call is on an object the one before gave, kept alive by its wrapper; the
        // item list is ours to free (`Id`).
        unsafe {
            let window = windows.Item(&VARIANT::from(i)).ok()?;
            let service: IServiceProvider = window.cast().ok()?;
            let browser: IShellBrowser = service.QueryService(&SID_STopLevelBrowser).ok()?;
            let view: IFolderView = browser.QueryActiveShellView().ok()?.cast().ok()?;
            let folder: IPersistFolder2 = view.GetFolder().ok()?;
            let id = Id(folder.GetCurFolder().ok()?);
            Some((view, id))
        }
    }

    fn focused(view: &IFolderView, folder: &Id, room: &mut [u16]) -> Option<PathBuf> {
        // SAFETY: a live object; the list is ours to free (`Id`).
        let child = unsafe { Id(view.Item(view.GetFocusedItem().ok()?).ok()?) };
        path(folder, &child, room)
    }

    /// The path of the view's item `child`.
    fn path(folder: &Id, child: &Id, room: &mut [u16]) -> Option<PathBuf> {
        // SAFETY: two live lists; the new one is ours to free (`Id`), and a null one is no list.
        let whole = Id(unsafe { ILCombine(Some(folder.0), Some(child.0)) });
        match whole.0.is_null() {
            true => None,
            false => whole.path(room),
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod imp {
    use super::*;

    pub fn of(_: &Path, _: Option<&Path>) -> Option<Order> {
        None
    }
}

#[cfg(test)]
#[path = "folder_order_tests.rs"]
mod tests;
