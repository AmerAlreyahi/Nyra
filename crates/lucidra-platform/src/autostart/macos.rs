// SPDX-License-Identifier: GPL-3.0-or-later
//! The macOS LaunchAgent (`<bundle id>.login.plist`).
// (also built on the other OSes: the file logic is plain and tested on every runner)
#![cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
use std::io;
use std::path::Path;

const LABEL: &str = "io.github.ameralreyahi.Lucidra.login";

/// `~/Library/LaunchAgents`.
#[cfg(target_os = "macos")]
pub(super) fn dir() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join("Library/LaunchAgents")
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The plist's text: `ProgramArguments` is the exe and `--tray`, `RunAtLoad`.
pub(super) fn text(exe: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>{LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n    <string>{}</string>\n    <string>{}</string>\n  </array>\n  <key>RunAtLoad</key><true/>\n</dict>\n</plist>\n",
        xml(&exe.display().to_string()),
        super::TRAY_ARG
    )
}

fn file(dir: &Path) -> std::path::PathBuf {
    dir.join(format!("{LABEL}.plist"))
}

pub(super) fn set(dir: &Path, on: bool, exe: &Path) -> io::Result<()> {
    match on {
        true => {
            std::fs::create_dir_all(dir)?;
            std::fs::write(file(dir), text(exe))
        }
        false => match std::fs::remove_file(file(dir)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// The command the plist runs (`"<exe>" --tray`), if there is one.
pub(super) fn command(dir: &Path) -> io::Result<Option<String>> {
    let text = match std::fs::read_to_string(file(dir)) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let strings: Vec<&str> = text
        .split("<string>")
        .skip(2) // (the label, then the arguments)
        .filter_map(|p| p.split("</string>").next())
        .collect();
    Ok(match strings.as_slice() {
        [exe, arg] => Some(format!(
            "\"{}\" {arg}",
            exe.replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&")
        )),
        _ => None,
    })
}
