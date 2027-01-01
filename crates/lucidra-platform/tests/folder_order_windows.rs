// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VIEW-2 on Windows, with a real Explorer window: its folder is stepped through as it lists
//! it, by size, turned round, and in groups. Skips (and says so) where no Explorer window comes
//! up; `LUCIDRA_REQUIRE_EXPLORER=1` makes that a failure.
#![cfg(windows)]
use std::ffi::OsString;
use std::io::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use lucidra_core::folder_order::Order;
use lucidra_platform::folder_order;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    FVM_DETAILS, FVM_ICON, FVM_LIST, FVM_TILE, IFolderView2, IShellBrowser, IShellItem,
    IShellItemArray, IShellWindows, IWebBrowser2, SID_STopLevelBrowser, SIGDN_NORMALDISPLAY,
    SORT_ASCENDING, SORT_DESCENDING, SORTCOLUMN, SORTDIRECTION, SVGIO_ALLVIEW,
    SVGIO_FLAG_VIEWORDER, ShellWindows,
};
use windows_core::{GUID, Interface};

/// PKEY_Size and PKEY_ItemTypeText / PKEY_ItemNameDisplay: the shell's storage property set.
const STORAGE: GUID = GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac);
const SIZE: PROPERTYKEY = PROPERTYKEY {
    fmtid: STORAGE,
    pid: 12,
};
const TYPE: PROPERTYKEY = PROPERTYKEY {
    fmtid: STORAGE,
    pid: 4,
};
const NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: STORAGE,
    pid: 10,
};

fn names(dir: &Path, opened: Option<&Path>) -> Vec<String> {
    match folder_order::of(dir, opened) {
        Some(Order::Shown(names)) => {
            let text = |n: OsString| n.to_string_lossy().into_owned();
            names.into_iter().map(text).collect()
        }
        _ => Vec::new(),
    }
}

/// Explorer answers a change when it has drawn it: waited for, 20 s at most.
fn wait_for(dir: &Path, want: &[&str]) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let got = names(dir, None);
        if got == want || Instant::now() > end {
            return got;
        }
        std::thread::sleep(Duration::from_millis(200));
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

fn sort(view: &IFolderView2, key: PROPERTYKEY, direction: SORTDIRECTION) {
    let by = [SORTCOLUMN {
        propkey: key,
        direction,
    }];
    // SAFETY: a live view and a slice that tells its length.
    unsafe { view.SetSortColumns(&by) }.unwrap();
}

/// What the window answers of its groups, its items' places and its order.
fn told(view: &IFolderView2) -> String {
    let mut key = PROPERTYKEY::default();
    let name = |f: IShellItem| {
        // SAFETY: a live item; the shell's own string, read before the test ends (and leaked).
        unsafe { f.GetDisplayName(SIGDN_NORMALDISPLAY).unwrap().to_string() }.unwrap()
    };
    // SAFETY: each call is on a live object, with keys and lists that outlive it.
    unsafe {
        let group = view.GetGroupBy(&raw mut key, None).map(|()| key.pid);
        let places: Vec<_> = (0..view.ItemCount(SVGIO_ALLVIEW).unwrap())
            .map(|i| {
                let at = view.Item(i).and_then(|id| view.GetItemPosition(id));
                let next = view.GetVisibleItem(i, false);
                (name(view.GetItem(i).unwrap()), at.map(|p| (p.x, p.y)), next)
            })
            .collect();
        let all: windows_core::Result<IShellItemArray> =
            view.Items(SVGIO_ALLVIEW | SVGIO_FLAG_VIEWORDER);
        let all = all.map(|all| {
            let item = |i| name(all.GetItemAt(i).unwrap());
            (0..all.GetCount().unwrap()).map(item).collect::<Vec<_>>()
        });
        format!("group {group:?}, places {places:?}, view order {all:?}")
    }
}

#[test]
fn ac_view_2_a_folder_is_stepped_through_as_its_explorer_window_lists_it() {
    // SAFETY: plain flags, once, on this test's own thread (which ends with it).
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let dir = std::env::temp_dir().join(format!("nyra-order-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sizes = [
        ("a.png", 300),
        ("b.jpg", 100_000),
        ("c.png", 20_000),
        ("d.jpg", 5),
    ];
    for (name, size) in sizes {
        std::fs::write(dir.join(name), vec![0u8; size]).unwrap();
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

    sort(&view, NAME, SORT_ASCENDING);
    let by_name = wait_for(&dir, &["a.png", "b.jpg", "c.png", "d.jpg"]);
    sort(&view, SIZE, SORT_DESCENDING);
    let largest = wait_for(&dir, &["b.jpg", "c.png", "a.png", "d.jpg"]);
    sort(&view, SIZE, SORT_ASCENDING);
    let smallest = wait_for(&dir, &["d.jpg", "a.png", "c.png", "b.jpg"]);
    let opened = names(&dir, Some(&dir.join("c.png")));
    // groups by type, by name in each: the groups' order is the window's (JPG before PNG)
    sort(&view, NAME, SORT_ASCENDING);
    // SAFETY: a live view and a key that outlives the call.
    unsafe { view.SetGroupBy(&TYPE, true) }.unwrap();
    let jpg_first = ["b.jpg", "d.jpg", "a.png", "c.png"];
    let grouped = [FVM_DETAILS, FVM_ICON, FVM_TILE, FVM_LIST].map(|mode| {
        // SAFETY: a live view and a mode of its own.
        unsafe { view.SetCurrentViewMode(mode.0.cast_unsigned()) }.unwrap();
        (mode.0, wait_for(&dir, &jpg_first), told(&view))
    });

    // SAFETY: a call without arguments on a live object.
    let _ = unsafe { browser.Quit() };
    drop((view, browser));
    std::thread::sleep(Duration::from_millis(500));
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(by_name, ["a.png", "b.jpg", "c.png", "d.jpg"]);
    assert_eq!(largest, ["b.jpg", "c.png", "a.png", "d.jpg"]);
    assert_eq!(smallest, ["d.jpg", "a.png", "c.png", "b.jpg"]);
    assert_eq!(
        opened, smallest,
        "the window is found by the opened file too"
    );
    for (mode, got, told) in &grouped {
        // (past the test's capture: what each Windows says, also where the test passes)
        let _ = writeln!(std::io::stderr(), "view mode {mode}: read {got:?}; {told}");
    }
    for (mode, got, told) in grouped {
        assert_eq!(got, jpg_first, "view mode {mode}: {told}");
    }
}
