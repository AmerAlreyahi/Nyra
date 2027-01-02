// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-platform: the few OS calls the toolkit does not make for us (PLAN.md §3).
//!
//! - [`console::attach_parent`]: a Windows release build is a GUI program (no console window on a
//!   double-click); started from a terminal it writes its `--version` / `PERF` lines there.
//! - [`disk`]: free space and the volume of a path (the Storage card).
//! - [`gpu`]: the one graphics API wgpu opens (start-up time and RAM).
//! - [`monitors`]: the monitors' work areas before the window exists, for
//!   `lucidra_core::placement`.
//! - [`snap`]: Windows 11's snap-layout flyout on Lucidra's own maximise button (ADR 0009).
//! - [`reveal`]: "Show in folder" and "Open with…" (the Viewer's error card, the right-click
//!   menus).
//! - [`drive`]: the discs this computer has open (the Videos page's card).
//! - [`folder_order`]: the order the file manager shows a folder in (the Viewer's ← / →).
//! - [`awake`]: no sleep while a video plays (AC-VIDEO-11).
//! - [`autostart`]: the OS's "open when you log in" entry (Settings › General).
//! - [`clipboard`]: files and pictures on the OS clipboard (Copy, Copy image).
//! - [`trash`], [`rename`], [`names`], [`fileop`]: move to the OS trash and put back, rename in
//!   place, the names an OS allows, and how those fail (the Viewer's Del, F2 and Undo).
//! - [`wallpaper`]: "Set as wallpaper" (this screen, all screens) and its Undo, per OS behind one
//!   trait with a fake for tests.
//! - [`power`]: the OS battery saver, told to us by the OS and never polled (Saver mode, ADR 0025).
//! - [`instance`]: one Lucidra per user and library; a second launch forwards its paths (ADR
//!   0015).
pub mod autostart;
pub mod awake;
pub mod cd;
pub mod clipboard;
pub mod console;
pub mod disk;
pub mod drive;
pub mod dropped;
pub mod fileop;
pub mod folder_order;
pub mod gpu;
pub mod instance;
pub mod monitors;
pub mod names;
pub mod noreplace;
pub mod os_media;
pub mod power;
pub mod rename;
pub mod replace;
pub mod reveal;
pub mod snap;
pub mod this_pc;
pub mod trash;
pub mod tray;
pub mod wallpaper;

#[cfg(any(test, feature = "testing"))]
pub mod testing;
