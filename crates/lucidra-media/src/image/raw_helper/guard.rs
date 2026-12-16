// SPDX-License-Identifier: GPL-3.0-or-later
//! The RAW helper's use of the shared OS guards (`lucidra_core::helper::guard`): its private temp
//! directory and the parent-owned temp file for large pixel buffers.
use std::path::PathBuf;

use crate::image::decode::Error;
#[cfg(all(test, unix))]
pub(super) use lucidra_core::helper::guard::note_once;
pub(super) use lucidra_core::helper::guard::open_for_write;

/// The directory name (`lucidra-raw-<uid>` under the temp dir) of this helper's files.
const DIR: &str = "lucidra-raw";

/// Parent-owned temp file for one large pixel buffer. Created by the parent with `create_new`
/// (0600) under an unpredictable name inside a per-user private directory (0700, owner checked),
/// and ALWAYS unlinked on drop (even on crash, OOM, or timeout). The helper only opens it.
pub(super) struct TempGuard(pub(super) PathBuf);

impl TempGuard {
    pub(super) fn new() -> Result<Self, Error> {
        let io = |e: std::io::Error| Error::Io(e.to_string());
        let dir = private_dir()?;
        // The owner's pid leads the name: the sweep removes the files of a pid that is gone.
        let path = dir.join(format!(
            "{}-{:016x}.rgba",
            std::process::id(),
            lucidra_core::helper::guard::random_u64()
        ));
        lucidra_core::helper::guard::create_private_file(&path).map_err(io)?;
        Ok(Self(path))
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The private directory (see `lucidra_core::helper::guard::private_dir`; swept once per process,
/// when the first helper starts or the first temp file is made).
pub(super) fn private_dir() -> Result<PathBuf, Error> {
    lucidra_core::helper::guard::private_dir(DIR).map_err(|e| Error::Io(e.to_string()))
}
