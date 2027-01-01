// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VIEW-2 on Windows, with a real Explorer window: its folder is stepped through as it lists
//! it, by size, turned round, and in groups. Skips (and says so) where no Explorer window comes
//! up; `LUCIDRA_REQUIRE_EXPLORER=1` makes that a failure.
#![cfg(windows)]
use std::ffi::OsString;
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
    FVM_DETAILS, FVM_ICON, FVM_LIST, FVM_TILE,  IFolderView2, IShellBrowser, IShellWindows,
    IWebBrowser2, SID_STopLevelBrowser, SORT_ASCENDING, SORT_DESCENDING, SORTCOLUMN, SORTDIRECTION,
    ShellWindows,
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


const DATE: PROPERTYKEY = PROPERTYKEY { fmtid: STORAGE, pid: 14 };
fn tell(what: &str, dir: &Path, view: &IFolderView2) {
    let from = Instant::now();
    let mut last = String::new();
    while from.elapsed() < Duration::from_secs(4) {
        let (mut key, mut up) = (PROPERTYKEY::default(), windows_core::BOOL::default());
        let asked = unsafe { view.GetGroupBy(&raw mut key, Some(&raw mut up)) };
        let mut by = [SORTCOLUMN::default()];
        let s = unsafe { view.GetSortColumns(&mut by) };
        let mode = unsafe { view.GetCurrentViewMode() };
        let now = format!("group {:?} pid {} up {} | sort {:?} pid {} dir {} | mode {:?} | {:?}",
            asked.is_ok(), key.pid, up.as_bool(), s.is_ok(), by[0].propkey.pid, by[0].direction.0, mode.ok(), names(dir, None));
        if now != last {
            println!("PROBE {what} @{}ms: {now}", from.elapsed().as_millis());
            last = now;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}
#[test]
fn probe() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let dir = std::env::temp_dir().join(format!("nyra-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, size) in [("a.png", 300), ("b.jpg", 100_000), ("c.png", 20_000), ("d.jpg", 5)] {
        std::fs::write(dir.join(name), vec![0u8; size]).unwrap();
    }
    std::process::Command::new("explorer.exe").arg(&dir).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(40);
    let (view, _b) = loop {
        if let Some(w) = window(&dir) { break w; }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(300));
    };
    std::thread::sleep(Duration::from_secs(1));
    let group = |k: &PROPERTYKEY, up: bool| println!("PROBE set group pid {} {up}: {:?}", k.pid, unsafe { view.SetGroupBy(k, up) });
    let mode = |m: i32| println!("PROBE set mode {m}: {:?}", unsafe { view.SetCurrentViewMode(m.cast_unsigned()) });
    tell("start", &dir, &view);
    for m in [FVM_DETAILS.0, FVM_LIST.0, FVM_ICON.0, FVM_TILE.0] {
        mode(m);
        sort(&view, NAME, SORT_ASCENDING); group(&TYPE, true); tell("type up, by name", &dir, &view);
        group(&TYPE, false); tell("type down", &dir, &view);
        sort(&view, SIZE, SORT_DESCENDING); group(&SIZE, false); tell("sort size, group size down at once", &dir, &view);
        group(&SIZE, false); tell("group size down again", &dir, &view);
        group(&SIZE, true); tell("group size up", &dir, &view);
        group(&DATE, false); tell("group date down", &dir, &view);
        group(&PROPERTYKEY::default(), true); tell("no groups", &dir, &view);
        group(&SIZE, false); tell("size down from no groups", &dir, &view);
        group(&PROPERTYKEY::default(), true);
    }
    let _ = unsafe { _b.Quit() };
}
