// SPDX-License-Identifier: GPL-3.0-or-later
//! lucidra-platform: the few OS calls the toolkit does not make for us (PLAN.md §3).
//!
//! - [`console::attach_parent`]: a Windows release build is a GUI program (no console window on a
//!   double-click); started from a terminal it writes its `--version` / `PERF` lines there.
//! - [`gpu`]: the one graphics API wgpu opens (start-up time and RAM).
//! - [`monitors`]: the monitors' work areas before the window exists, for
//!   `lucidra_core::placement`.
//! - [`snap`]: Windows 11's snap-layout flyout on Lucidra's own maximise button (ADR 0009).
//! - [`reveal`]: "Show in folder" and "Open with…" (the Viewer's error card, the right-click
//!   menus).
//! - [`awake`]: no sleep while a video plays (AC-VIDEO-11).
//! - [`clipboard`]: files and pictures on the OS clipboard (Copy, Copy image).
//! - [`instance`]: one Lucidra per user and library; a second launch forwards its paths (ADR
//!   0015).
pub mod awake;
pub mod clipboard;
pub mod console;
pub mod gpu;
pub mod instance;
pub mod monitors;
pub mod reveal;
pub mod snap;
