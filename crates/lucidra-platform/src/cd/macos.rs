// SPDX-License-Identifier: GPL-3.0-or-later
//! macOS: an audio CD is mounted as a folder (`cddafs`); `files.rs` reads it.
use std::io;
use std::path::Path;
use std::sync::Arc;

use super::{Reads, files::Folder};

pub fn names() -> Vec<String> {
    (crate::drive::imp::of(&[b"cddafs"]).into_iter())
        .filter_map(|m| m.root.to_str().map(str::to_owned))
        .collect()
}

pub fn open(name: &str) -> io::Result<Arc<dyn Reads>> {
    Ok(Arc::new(Folder::open(Path::new(name))?))
}

pub fn eject(name: &str) -> io::Result<()> {
    // (the system's own tool: the call behind it needs a framework and a run loop)
    let out = std::process::Command::new("/usr/sbin/diskutil")
        .args(["eject", name])
        .stdin(std::process::Stdio::null())
        .output()?;
    match out.status.success() {
        true => Ok(()),
        false => Err(io::ErrorKind::ResourceBusy.into()),
    }
}
