// SPDX-License-Identifier: GPL-3.0-or-later
//! "Open Nyra when you log in" (docs/specs/settings-v02.md AC-SET2-2): the OS's own start-up
//! entry, running `"<this exe>" --tray`. One entry per user, written and removed here; the
//! settings file holds the choice, this is the effect.
//!
//! - Windows (Setup and zip): `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `Nyra`.
//! - Linux: `$XDG_CONFIG_HOME/autostart/nyra.desktop` (`Exec` is `$APPIMAGE` when set).
//! - macOS: `~/Library/LaunchAgents/<bundle id>.login.plist`.
//!
//! Every call touches the disk or the registry: call them off the UI thread.
// ponytail: no MSIX `StartupTask` yet (a packaged app cannot write the Run key); macOS uses a
// LaunchAgent, not `SMAppService` (a new crate).
use std::io;
use std::path::{Path, PathBuf};

mod linux;
mod macos;
#[cfg(windows)]
mod windows;

/// The argument the entry starts Nyra with: no window, the tray (or a minimised window).
pub const TRAY_ARG: &str = "--tray";

/// The command line the entry runs: `"<exe>" --tray`.
pub fn command(exe: &Path) -> String {
    format!("\"{}\" {TRAY_ARG}", exe.display())
}

/// The program the entry should start: the AppImage when there is one (the exe inside it is a
/// temporary mount), else this exe.
fn target() -> io::Result<PathBuf> {
    match std::env::var_os("APPIMAGE").filter(|a| !a.is_empty()) {
        Some(image) => Ok(PathBuf::from(image)),
        None => std::env::current_exe(),
    }
}

/// Turns the entry on (written for this exe) or off (removed).
pub fn set(on: bool) -> io::Result<()> {
    let exe = target()?;
    imp_set(on, &exe)
}

/// Rewrites the entry when it points at another path (a moved app, a renamed AppImage, an
/// update); does nothing when it is current or absent. Returns whether it rewrote.
pub fn refresh() -> io::Result<bool> {
    let exe = target()?;
    match imp_command()? {
        Some(have) if have != command(&exe) => imp_set(true, &exe).map(|()| true),
        _ => Ok(false),
    }
}

/// The command the entry has now, if there is one.
pub fn current() -> io::Result<Option<String>> {
    imp_command()
}

#[cfg(target_os = "linux")]
fn imp_set(on: bool, exe: &Path) -> io::Result<()> {
    linux::set(&linux::dir(), on, exe)
}
#[cfg(target_os = "linux")]
fn imp_command() -> io::Result<Option<String>> {
    linux::command(&linux::dir())
}

#[cfg(target_os = "macos")]
fn imp_set(on: bool, exe: &Path) -> io::Result<()> {
    macos::set(&macos::dir(), on, exe)
}
#[cfg(target_os = "macos")]
fn imp_command() -> io::Result<Option<String>> {
    macos::command(&macos::dir())
}

#[cfg(windows)]
fn imp_set(on: bool, exe: &Path) -> io::Result<()> {
    windows::set(on, exe)
}
#[cfg(windows)]
fn imp_command() -> io::Result<Option<String>> {
    windows::command()
}

#[cfg(test)]
#[path = "autostart_tests.rs"]
mod tests;
