// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows Setup channel (ADR 0026 §7): the staged `Nyra-Setup-x64.exe` runs silently over the
//! current install (same AppId, same folder), then Nyra exits.
use std::path::Path;

use crate::error::Error;

/// Setup's command line. `/DIR` is the current folder: Setup reuses the previous folder anyway,
/// this is belt and braces (never a second copy at the default folder); `/relaunch=1` makes it
/// start Nyra again.
pub fn args(install_dir: &Path, log: &Path, relaunch: bool) -> Vec<String> {
    let mut a: Vec<String> = [
        "/VERYSILENT",
        "/SUPPRESSMSGBOXES",
        "/CURRENTUSER",
        "/NORESTART",
        "/FORCECLOSEAPPLICATIONS",
    ]
    .map(String::from)
    .to_vec();
    a.push(format!("/DIR=\"{}\"", install_dir.display()));
    a.push(format!("/LOG=\"{}\"", log.display()));
    if relaunch {
        a.push("/relaunch=1".into());
    }
    a
}

/// Starts Setup and returns at once (it waits for Nyra to close, `CloseApplications`).
#[cfg(windows)]
pub fn launch(setup: &Path, install_dir: &Path, log: &Path, relaunch: bool) -> Result<(), Error> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    let mut cmd = std::process::Command::new(setup);
    for a in args(install_dir, log, relaunch) {
        // (raw: Setup parses its own quotes in /DIR="…")
        cmd.raw_arg(a);
    }
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map(drop)
        .map_err(|e| Error::ApplyFailed(e.to_string()))
}

#[cfg(not(windows))]
pub fn launch(_: &Path, _: &Path, _: &Path, _: bool) -> Result<(), Error> {
    Err(Error::Unsupported("Setup updates run on Windows"))
}
