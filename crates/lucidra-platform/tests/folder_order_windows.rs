// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VIEW-2 on Windows, with a real Explorer window: its folder is stepped through in the order
//! Explorer draws it in (its accessibility tree tells), whatever the sort, the groups and the
//! view. Skips (and says so) where no Explorer window comes up; `LUCIDRA_REQUIRE_EXPLORER=1`
//! makes that a failure.
#![cfg(windows)]
use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use lucidra_core::folder_order::Order;
use lucidra_platform::folder_order;
use windows::Win32::Foundation::{HWND, PROPERTYKEY};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_ControlTypePropertyId,
    UIA_ListItemControlTypeId,
};
use windows::Win32::UI::Shell::{
    FVM_DETAILS, FVM_ICON, FVM_LIST, FVM_TILE, IFolderView2, IShellBrowser, IShellWindows,
    IWebBrowser2, SID_STopLevelBrowser, SORT_ASCENDING, SORT_DESCENDING, SORTCOLUMN, SORTDIRECTION,
    ShellWindows,
};
use windows_core::{GUID, Interface};

/// PKEY_ItemTypeText, PKEY_ItemNameDisplay, PKEY_Size and PKEY_DateModified: the shell's storage
/// property set.
const fn storage(pid: u32) -> PROPERTYKEY {
    PROPERTYKEY {
        fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac),
        pid,
    }
}
const TYPE: PROPERTYKEY = storage(4);
const NAME: PROPERTYKEY = storage(10);
const SIZE: PROPERTYKEY = storage(12);
const DATE: PROPERTYKEY = storage(14);

/// Each file by its letter, its size, and how many days ago it changed.
const FILES: [(&str, usize, u64); 6] = [
    ("a.png", 300, 0),
    ("b.jpg", 100_000, 800),
    ("c.png", 20_000, 40),
    ("d.jpg", 5, 0),
    ("m.png", 200_000, 800),
    ("z.jpg", 50, 41),
];

/// The order Nyra steps through the folder in, a letter a file.
fn nyra(dir: &Path, opened: Option<&Path>) -> String {
    match folder_order::of(dir, opened) {
        Some(Order::Shown(names)) => names.iter().filter_map(letter).collect(),
        _ => String::new(),
    }
}

fn letter(name: &OsString) -> Option<char> {
    name.to_string_lossy().chars().next()
}

/// The order the window draws its files in, a letter a file (Explorer may leave out the
/// extensions).
fn drawn(ui: &IUIAutomation, window: HWND) -> windows_core::Result<String> {
    // SAFETY: COM is up on this thread; each call is on an object the one before gave.
    unsafe {
        let items = ui.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ListItemControlTypeId.0),
        )?;
        let all = ui
            .ElementFromHandle(window)?
            .FindAll(TreeScope_Descendants, &items)?;
        let mut letters = String::new();
        for i in 0..all.Length()? {
            let name = all.GetElement(i)?.CurrentName()?.to_string();
            let file = |(f, ..): &&(&str, usize, u64)| *f == name || f[..1] == name;
            letters.extend(FILES.iter().find(file).map(|(f, ..)| &f[..1]));
        }
        Ok(letters)
    }
}

/// What the window draws and what Nyra says, once the window draws `want` (or after 10 s), and
/// has for a while: Explorer answers a change when it has drawn it.
fn settled(
    mut drawn: impl FnMut() -> String,
    mut nyra: impl FnMut() -> String,
    want: &str,
) -> (String, String) {
    let end = Instant::now() + Duration::from_secs(10);
    let mut same = 0;
    loop {
        let now = (drawn(), nyra());
        same = if now.0 == want && now.1 == want {
            same + 1
        } else {
            0
        };
        if same == 3 || Instant::now() > end {
            return now;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The view of the window on `dir`, and the window to close.
fn window(dir: &Path) -> Option<(IFolderView2, IWebBrowser2)> {
    let leaf = dir.file_name()?.to_string_lossy().to_lowercase();
    // SAFETY: COM is up on this thread; each call is on an object the one before gave.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        (0..windows.Count().ok()?).find_map(|i| {
            let window = windows.Item(&VARIANT::from(i)).ok()?;
            let browser: IWebBrowser2 = window.cast().ok()?;
            let url = browser.LocationURL().ok()?.to_string().to_lowercase();
            if !url.ends_with(&leaf) {
                return None;
            }
            let service: IServiceProvider = window.cast().ok()?;
            let shell: IShellBrowser = service.QueryService(&SID_STopLevelBrowser).ok()?;
            let view = shell.QueryActiveShellView().ok()?.cast().ok()?;
            Some((view, browser))
        })
    }
}

#[test]
fn ac_view_2_a_folder_is_stepped_through_as_its_explorer_window_draws_it() {
    // SAFETY: plain flags, once, on this test's own thread (which ends with it).
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let dir = std::env::temp_dir().join(format!("nyra-order-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, size, days) in FILES {
        let path = dir.join(name);
        std::fs::write(&path, vec![0u8; size]).unwrap();
        // (two of one day differ too: the larger is the older)
        let ago = Duration::from_secs(days * 86_400 + size as u64 / 100);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() - ago).unwrap();
    }
    assert_eq!(folder_order::of(&dir, None), None, "no window shows it yet");

    let mut asked = std::process::Command::new("explorer.exe")
        .arg(&dir)
        .spawn()
        .unwrap();
    let up = Instant::now() + Duration::from_secs(40);
    let found = loop {
        match window(&dir) {
            Some(w) => break Some(w),
            None if Instant::now() > up => break None,
            None => std::thread::sleep(Duration::from_millis(300)),
        }
    };
    // (it hands the folder to the running Explorer and ends; the one of a machine without a
    // desktop would stay)
    let _ = asked.kill();
    let _ = asked.wait();
    let Some((view, browser)) = found else {
        let required = std::env::var_os("LUCIDRA_REQUIRE_EXPLORER").is_some_and(|v| v == "1");
        assert!(!required, "no Explorer window came up");
        eprintln!("SKIPPED: no Explorer window came up on this machine");
        return;
    };
    // SAFETY: live objects; COM is up on this thread.
    let (ui, frame): (IUIAutomation, HWND) = unsafe {
        let ui = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).unwrap();
        (ui, HWND(browser.HWND().unwrap().0 as *mut _))
    };
    let look = |want: &str| {
        let shown = || drawn(&ui, frame).unwrap_or_default();
        settled(shown, || nyra(&dir, None), want)
    };
    let sort = |by: PROPERTYKEY, direction: SORTDIRECTION| {
        let by = [SORTCOLUMN {
            propkey: by,
            direction,
        }];
        // SAFETY: a live view and a slice that tells its length.
        unsafe { view.SetSortColumns(&by) }.unwrap();
    };
    // SAFETY: a live view and a key that outlives the call.
    let group = |by: PROPERTYKEY, up: bool| unsafe { view.SetGroupBy(&raw const by, up) }.unwrap();
    // SAFETY: a live view and a mode of its own.
    let mode = |m: i32| unsafe { view.SetCurrentViewMode(m.cast_unsigned()) }.unwrap();

    let mut seen = Vec::new();
    let mut see = |what: &str, want: &'static str| seen.push((what.to_owned(), want, look(want)));
    mode(FVM_DETAILS.0);
    sort(NAME, SORT_ASCENDING);
    see("by name", "abcdmz");
    sort(SIZE, SORT_DESCENDING);
    see("largest first", "mbcazd");
    sort(SIZE, SORT_ASCENDING);
    see("smallest first", "dzacbm");
    let opened = nyra(&dir, Some(&dir.join("c.png")));
    sort(DATE, SORT_DESCENDING);
    see("newest first", "daczbm");
    // groups: plain values (JPG, PNG) and Windows' own ranges (16 KB to 1 MB, a long time ago,
    // A to H), the files in each by another property or the same
    group(TYPE, true);
    see("newest first, by type", "dzbacm");
    sort(NAME, SORT_ASCENDING);
    see("by name, by type", "bdzacm");
    for m in [FVM_ICON, FVM_TILE, FVM_LIST, FVM_DETAILS] {
        mode(m.0);
        see(&format!("by name, by type, view {}", m.0), "bdzacm");
    }
    group(TYPE, false);
    see("by name, by type turned round", "acmbdz");
    group(SIZE, false);
    see("by name, by size", "bcmadz");
    group(SIZE, true);
    see("by name, by size turned round", "adzbcm");
    sort(SIZE, SORT_DESCENDING);
    see("largest first, by size turned round", "azdmbc");
    group(SIZE, false);
    see("largest first, by size", "mbcazd");
    group(DATE, false);
    see("largest first, by date", "admbcz");
    group(NAME, false);
    see("largest first, by letter turned round", "zmbcad");

    // SAFETY: a call without arguments on a live object.
    let _ = unsafe { browser.Quit() };
    drop((view, browser));
    std::thread::sleep(Duration::from_millis(500));
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        opened, "dzacbm",
        "the window is found by the opened file too"
    );
    for (what, want, (drawn, nyra)) in seen {
        assert_eq!(nyra, drawn, "{what}: Nyra, and what Explorer draws");
        assert_eq!(drawn, want, "{what}: what Explorer draws");
    }
}
