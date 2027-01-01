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
    use std::cmp::Ordering;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PVCF_DEFAULT, PVCU_DEFAULT, PropVariantCompareEx,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize, IServiceProvider,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyDescription, PDGR_DISCRETE, PDGR_ENUMERATED, PSGetPropertyDescription,
    };
    use windows::Win32::UI::Shell::{
        GPFIDL_DEFAULT, IFolderView, IFolderView2, ILCombine, IPersistFolder2, IShellBrowser,
        IShellItem2, IShellWindows, SHGetPathFromIDListEx, SID_STopLevelBrowser, SVGIO_ALLVIEW,
        ShellWindows,
    };
    use windows_core::{BOOL, Interface};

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
        let groups = Groups::of(&view);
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
                let group = groups.as_ref().and_then(|g| g.value(i));
                files.push((group.unwrap_or_default(), path.file_name()?.to_owned()));
            }
        }
        if let Some(groups) = groups {
            files.sort_by(|(a, _), (b, _)| groups.cmp(a, b));
        }
        (!files.is_empty()).then(|| files.into_iter().map(|(_, name)| name).collect())
    }

    /// The groups a window shows its files in, one per value of a property (the type, the
    /// camera, the rating). Explorer numbers its files by the sort alone, never by the group, and
    /// neither their places (`GetItemPosition`: not implemented) nor `SVGIO_FLAG_VIEWORDER` tell
    /// (measured on Windows Server 2025, 2027-01-01): the groups are made again here.
    struct Groups {
        view: IFolderView2,
        key: PROPERTYKEY,
        ascending: bool,
    }

    impl Groups {
        /// `None`: no groups, or groups of a range of values (A to H, last week, 1 to 128 MB).
        /// Those follow the sort where both are by the same property, as Downloads is; where they
        /// are not, the files keep the sort's order.
        fn of(view: &IFolderView) -> Option<Groups> {
            let view: IFolderView2 = view.cast().ok()?;
            let (mut key, mut ascending) = (PROPERTYKEY::default(), BOOL::default());
            let mut told = std::ptr::null_mut();
            // SAFETY: a live object, and places that outlive each call; the description is ours
            // to release, which its wrapper does.
            let range = unsafe {
                view.GetGroupBy(&raw mut key, Some(&raw mut ascending))
                    .ok()?;
                if key == PROPERTYKEY::default() {
                    return None;
                }
                PSGetPropertyDescription(&raw const key, &IPropertyDescription::IID, &raw mut told)
                    .ok()?;
                IPropertyDescription::from_raw(told)
                    .GetGroupingRange()
                    .ok()?
            };
            [PDGR_DISCRETE, PDGR_ENUMERATED]
                .contains(&range)
                .then_some(Groups {
                    view,
                    key,
                    ascending: ascending.as_bool(),
                })
        }

        /// What file `i` has for the property.
        fn value(&self, i: i32) -> Option<PROPVARIANT> {
            // SAFETY: live objects and a key that outlives the call.
            unsafe {
                let file: IShellItem2 = self.view.GetItem(i).ok()?;
                file.GetProperty(&raw const self.key).ok()
            }
        }

        fn cmp(&self, a: &PROPVARIANT, b: &PROPVARIANT) -> Ordering {
            // SAFETY: two live values.
            let by = unsafe { PropVariantCompareEx(a, b, PVCU_DEFAULT, PVCF_DEFAULT).cmp(&0) };
            if self.ascending { by } else { by.reverse() }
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
