// SPDX-License-Identifier: GPL-3.0-or-later
//! MSIX channel (ADR 0026 §7): Windows registers the new package when Nyra is not running
//! (`-DeferRegistrationWhenPackagesAreInUse` is `AddPackageOptions.DeferRegistrationWhenPackagesAreInUse`).
use std::path::Path;

use crate::error::Error;

/// The PowerShell command that updates the package from `file` (single-quoted path).
pub fn command(file: &Path) -> String {
    format!(
        "Add-AppxPackage -Path '{}' -DeferRegistrationWhenPackagesAreInUse",
        file.display().to_string().replace('\'', "''")
    )
}

/// ponytail: PowerShell's cmdlet instead of the `windows` crate's `PackageManager`: the same API
/// without a new dependency; move to the crate if the 100 ms start of powershell.exe is a problem.
#[cfg(windows)]
pub fn launch(file: &Path) -> Result<(), Error> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &command(file)])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(drop)
        .map_err(|e| Error::ApplyFailed(e.to_string()))
}

#[cfg(not(windows))]
pub fn launch(_: &Path) -> Result<(), Error> {
    Err(Error::Unsupported("MSIX updates run on Windows"))
}
