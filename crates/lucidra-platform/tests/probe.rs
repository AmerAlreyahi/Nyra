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


use windows::Win32::System::Variant::VT_I4;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::{ICategorizer, ICategoryProvider, IShellFolder, CATEGORY_INFO, CATSORT_DEFAULT, SVGIO_ALLVIEW};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::Foundation::HWND;
const DATE: PROPERTYKEY = PROPERTYKEY { fmtid: STORAGE, pid: 14 };
fn kind(k: &PROPERTYKEY) -> &'static str { match k.pid { 12 => "size", 4 => "type", 10 => "name", 14 => "date", _ => "none" } }
/// What is drawn, from the accessibility tree.
fn drawn(ui: &IUIAutomation, hwnd: HWND) -> windows_core::Result<String> {
    unsafe {
        let root = ui.ElementFromHandle(hwnd)?;
        let item = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ListItemControlTypeId.0))?;
        let group = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_GroupControlTypeId.0))?;
        let all = root.FindAll(TreeScope_Descendants, &ui.CreateOrCondition(&item, &group)?)?;
        let mut out = Vec::new();
        for i in 0..all.Length()? {
            let e = all.GetElement(i)?;
            let n = e.CurrentName()?.to_string();
            if e.CurrentControlType()? == UIA_GroupControlTypeId { if n.contains('(') || n.len() < 40 { out.push(format!("[{n}]")) } } else {
                let r = e.CurrentBoundingRectangle()?;
                out.push(format!("{n}@{},{}", r.left, r.top));
            }
        }
        Ok(out.join(" "))
    }
}
fn groups(view: &IFolderView2, key: &PROPERTYKEY) -> windows_core::Result<String> {
    unsafe {
        let folder: IShellFolder = view.GetFolder()?;
        let provider: ICategoryProvider = folder.CreateViewObject(HWND::default())?;
        let id = provider.GetCategoryForSCID(key)?;
        let by: ICategorizer = provider.CreateCategory(&id)?;
        let mut out = Vec::new();
        let mut ids = Vec::new();
        for i in 0..view.ItemCount(SVGIO_ALLVIEW)? {
            let child: *const ITEMIDLIST = view.Item(i)?;
            let mut got = 0u32;
            by.GetCategory(1, &raw const child, &raw mut got)?;
            let mut info = CATEGORY_INFO::default();
            let named = by.GetCategoryInfo(got, &raw mut info).is_ok();
            let end = info.wszName.iter().position(|c| *c == 0).unwrap_or(0);
            let cmp: Vec<i32> = ids.iter().map(|other| {
                let r = (Interface::vtable(&by).CompareCategory)(Interface::as_raw(&by), CATSORT_DEFAULT, got, *other);
                i32::from((r.0 & 0xffff) as i16)
            }).collect();
            ids.push(got);
            out.push(format!("{got}:{named}:{}:{cmp:?}", String::from_utf16_lossy(&info.wszName[..end])));
        }
        Ok(out.join(" "))
    }
}
#[test]
fn probe() {
    let _ = VT_I4;
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let dir = std::env::temp_dir().join(format!("nyra-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, size, days) in [("a.png", 300, 0), ("b.jpg", 100_000, 800), ("c.png", 20_000, 40), ("d.jpg", 5, 0), ("m.png", 200_000, 800), ("z.jpg", 50, 41)] {
        let p = dir.join(name);
        std::fs::write(&p, vec![0u8; size]).unwrap();
        let t = std::time::SystemTime::now() - Duration::from_secs(days * 86400 + size as u64);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
    }
    std::process::Command::new("explorer.exe").arg(&dir).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(40);
    let (view, b) = loop {
        if let Some(w) = window(&dir) { break w; }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(300));
    };
    std::thread::sleep(Duration::from_secs(1));
    let hwnd = HWND(unsafe { b.HWND() }.unwrap().0 as *mut _);
    let ui: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL) }.unwrap();
    unsafe { view.SetCurrentViewMode(FVM_DETAILS.0.cast_unsigned()) }.unwrap();
    let _ = (FVM_ICON, FVM_LIST, FVM_TILE, wait_for);
    let raw = || {
        let n = unsafe { view.ItemCount(SVGIO_ALLVIEW) }.unwrap();
        (0..n).map(|i| unsafe {
            let item: windows::Win32::UI::Shell::IShellItem2 = view.GetItem(i).unwrap();
            item.GetDisplayName(windows::Win32::UI::Shell::SIGDN_PARENTRELATIVEPARSING).unwrap().to_string().unwrap()
        }).collect::<Vec<_>>().join(" ")
    };
    let show = |what: String| {
        std::thread::sleep(Duration::from_millis(900));
        println!("PROBE {what}: nyra {:?} raw {:?}", names(&dir, None).join(" "), raw());
        println!("PROBE    drawn {:?}", drawn(&ui, hwnd).unwrap().replace("[Property Field] [View Modes]", "").replace("[] ", ""));
    };
    let _ = groups;
    for (from, up) in [(TYPE, false), (TYPE, true), (NAME, false), (DATE, true)] {
        for to in [SIZE, DATE, TYPE] {
            for down in [true, false] {
                unsafe { view.SetGroupBy(&PROPERTYKEY::default(), true) }.unwrap();
                sort(&view, NAME, SORT_ASCENDING);
                unsafe { view.SetGroupBy(&from, up) }.unwrap();
                show(format!("1 sort name, group {} {up}", kind(&from)));
                sort(&view, SIZE, SORT_DESCENDING);
                show("2 then sort size down".into());
                unsafe { view.SetGroupBy(&to, !down) }.unwrap();
                show(format!("3 then group {} {}", kind(&to), !down));
            }
        }
    }
    let _ = unsafe { b.Quit() };
}
