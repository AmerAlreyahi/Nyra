// SPDX-License-Identifier: GPL-3.0-or-later
//! "Show in folder" (the Viewer's error card, AC-VIEW-10): the OS file manager opens on the
//! file's folder, the file selected where the platform can (Windows Explorer, macOS Finder;
//! Linux opens the folder through the desktop's default handler). A user action only; blocking
//! (it waits for the launcher): call it from a worker thread.
use std::io;
use std::path::Path;
use std::process::Command;

/// Opens the file manager at `path` (its folder, `path` selected where possible).
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    let mut command = command(path)?;
    // the launchers return at once (Explorer's exit code is 1 even when it worked: not checked)
    command.status().map(|_| ())
}

#[cfg(windows)]
fn command(path: &Path) -> io::Result<Command> {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new("explorer.exe");
    // explorer parses its own command line: `/select,"<path>"` as one raw argument
    c.raw_arg(format!("/select,\"{}\"", path.display()));
    Ok(c)
}

#[cfg(target_os = "macos")]
fn command(path: &Path) -> io::Result<Command> {
    let mut c = Command::new("open");
    c.arg("-R").arg(path);
    Ok(c)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn command(path: &Path) -> io::Result<Command> {
    // ponytail: the folder opens without the file selected; the FileManager1 D-Bus call
    // (ShowItems) selects it, once a D-Bus client is in the tree for something else.
    let folder = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let mut c = Command::new("xdg-open");
    c.arg(folder);
    Ok(c)
}

#[cfg(not(any(unix, windows)))]
fn command(_: &Path) -> io::Result<Command> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "no file manager",
    ))
}
