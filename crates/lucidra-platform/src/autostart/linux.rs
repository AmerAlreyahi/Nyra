// SPDX-License-Identifier: GPL-3.0-or-later
//! The XDG autostart entry (`nyra.desktop`).
// (also built on the other OSes: the file logic is plain and tested on every runner)
#![cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
use std::io;
use std::path::Path;

const FILE: &str = "nyra.desktop";

/// `$XDG_CONFIG_HOME/autostart`, else `~/.config/autostart`.
#[cfg(target_os = "linux")]
pub(super) fn dir() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .unwrap_or_default();
    base.join("autostart")
}

/// The desktop entry's text for `exe`.
pub(super) fn text(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Nyra\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        super::command(exe)
    )
}

pub(super) fn set(dir: &Path, on: bool, exe: &Path) -> io::Result<()> {
    let file = dir.join(FILE);
    match on {
        true => {
            std::fs::create_dir_all(dir)?;
            std::fs::write(file, text(exe))
        }
        false => match std::fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// The `Exec` line of the entry, if there is one.
pub(super) fn command(dir: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(dir.join(FILE)) {
        Ok(t) => Ok(t
            .lines()
            .find_map(|l| l.strip_prefix("Exec=").map(str::to_string))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
