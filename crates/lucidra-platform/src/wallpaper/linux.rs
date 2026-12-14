// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux (and the other Unix desktops): the desktop's own tool, found by `detect`, run as a
//! program with its arguments (no shell). Every call blocks until the tool is done: the app runs
//! them on a worker thread.
//!
//! ponytail: no per-screen wallpaper on Linux yet (GNOME has one for all screens; Plasma, XFCE and
//! the compositors have per-output ones): "This screen" sets every screen, as "All screens". Add
//! per-output targets (KDE's `desktops()[i]`, `xfconf` monitor names, `swaymsg output NAME`) when
//! an owner test asks.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use super::detect::{self, Adapter, Cmd};
use super::{DEFAULT_ROOM, Desktop, Failure, Previous, Resolved, Scope, Spot, Target};

#[derive(Debug, Default)]
pub struct Linux {
    /// Found on the first call (a worker thread): the PATH is scanned there, not at start-up.
    adapter: OnceLock<Option<Adapter>>,
}

impl Linux {
    pub fn new() -> Linux {
        Linux::default()
    }

    fn adapter(&self) -> Option<Adapter> {
        *self
            .adapter
            .get_or_init(|| detect::detect(&|k| std::env::var(k).ok(), &on_path))
    }
}

/// `program` is an executable file in one of the PATH's folders.
fn on_path(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|d| d.join(program).is_file())
}

/// Runs `cmd`; its standard output.
fn run(cmd: &Cmd) -> Result<String, Failure> {
    let out = Command::new(&cmd.program)
        .args(&cmd.args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Failure::Unsupported,
            _ => Failure::of_io(&e),
        })?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        false => Err(Failure::Failed(format!(
            "{} exited with {}",
            cmd.program, out.status
        ))),
    }
}

impl Desktop for Linux {
    fn resolve(&self, _: Scope, _: Spot) -> Result<Resolved, Failure> {
        self.adapter().ok_or(Failure::Unsupported)?;
        Ok(Resolved {
            target: Target::All,
            room: DEFAULT_ROOM,
        })
    }

    fn previous(&self, _: &Target) -> Option<Previous> {
        let first = detect::get_cmds(self.adapter()?).first().cloned()?;
        let path = detect::parse_got(&run(&first).ok()?)?;
        Some(vec![(Target::All, path)])
    }

    fn set(&self, _: &Target, picture: &Path) -> Result<(), Failure> {
        let adapter = self.adapter().ok_or(Failure::Unsupported)?;
        let cmds = match adapter {
            Adapter::Xfce => {
                let listing = run(&Cmd {
                    program: "xfconf-query".into(),
                    args: vec!["-c".into(), "xfce4-desktop".into(), "-l".into()],
                })?;
                detect::xfce_props(&listing)
                    .iter()
                    .map(|p| detect::xfce_set(p, picture))
                    .collect()
            }
            other => detect::set_cmds(other, picture, &on_path),
        };
        if cmds.is_empty() {
            return Err(Failure::Unsupported);
        }
        cmds.iter().try_for_each(|c| run(c).map(drop))
    }

    fn in_use(&self) -> Option<Vec<PathBuf>> {
        let adapter = self.adapter()?;
        // ponytail: a desktop that cannot be asked (KDE, XFCE, the compositors) has one wallpaper
        // for every screen, the one just set, which the clean-up keeps as the newest copy: an empty
        // list. A gsettings desktop that fails to answer is "unknown".
        detect::get_cmds(adapter)
            .iter()
            .map(|c| run(c).ok().and_then(|o| detect::parse_got(&o)))
            .collect::<Option<Vec<_>>>()
            .or_else(|| detect::get_cmds(adapter).is_empty().then(Vec::new))
    }
}
