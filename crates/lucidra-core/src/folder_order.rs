// SPDX-License-Identifier: GPL-3.0-or-later
//! The order the OS's file manager shows a folder in, as the Viewer steps through it
//! (docs/specs/image-viewer.md AC-VIEW-2). Found by `lucidra_platform::folder_order`, applied by
//! `lucidra_media::image::folder`.
use std::ffi::OsString;

/// What a file manager sorts a folder by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Name,
    Size,
    Type,
    Modified,
    Accessed,
    Created,
}

/// How a folder is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    /// The names as the window lists them, first to last.
    Shown(Vec<OsString>),
    /// Sorted by `key`, from Z to A (the largest, the newest first) when `reversed`.
    By { key: Key, reversed: bool },
}
