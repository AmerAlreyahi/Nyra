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
use std::time::{Duration, Instant};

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

/// A tool that has not answered by now is killed: qdbus waits 25 s for a Plasma that is not there.
const DEADLINE: Duration = Duration::from_secs(5);

/// A tool that exits 0 and still says no: hyprctl answers "ok" or the error's words.
fn refused(program: &str, answer: &str) -> bool {
    program == "hyprctl" && answer.trim() != "ok"
}

/// Runs `cmd`; its standard output. Killed (and an error) after [`DEADLINE`].
fn run(cmd: &Cmd) -> Result<String, Failure> {
    run_within(cmd, DEADLINE)
}

/// What `program` prints, asked for something else than a wallpaper (`folder_order.rs`); `None`:
/// it is not there, failed or did not answer in time.
pub(crate) fn ask(program: &str, args: &[&str]) -> Option<String> {
    let cmd = Cmd {
        program: program.into(),
        args: args.iter().map(|a| (*a).into()).collect(),
        optional: false,
    };
    run_within(&cmd, Duration::from_secs(2)).ok()
}

fn run_within(cmd: &Cmd, deadline: Duration) -> Result<String, Failure> {
    let mut child = Command::new(&cmd.program)
        .args(&cmd.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Failure::Unsupported,
            _ => Failure::of_io(&e),
        })?;
    // (read on a thread: a tool that fills the pipe must not stall the wait below)
    let mut out = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(o) = out.as_mut() {
            let _ = std::io::Read::read_to_string(o, &mut text);
        }
        text
    });
    let end = Instant::now() + deadline;
    // ponytail: a 10 ms poll of `try_wait` (std has no timed wait); at most a few polls a second
    // for a call the user asked for, so no busy loop. Use a pidfd / `wait_timeout` crate if a
    // desktop's tool ever needs to be waited on for long.
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                // (the reader is left to end by itself: a grandchild that kept the pipe open must
                // not hold us here)
                drop(reader);
                return Err(Failure::Failed(format!("{} timed out", cmd.program)));
            }
            Err(e) => {
                // (the child is ours to stop and reap whatever went wrong)
                let _ = child.kill();
                let _ = child.wait();
                drop(reader);
                return Err(Failure::of_io(&e));
            }
        }
    };
    let text = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(Failure::Failed(format!(
            "{} exited with {status}",
            cmd.program
        )));
    }
    // (hyprctl exits 0 whatever happened: its answer is "ok" or the error's words)
    if refused(&cmd.program, &text) {
        return Err(Failure::Failed(format!("hyprctl said: {}", text.trim())));
    }
    Ok(text)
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
        // (a line break would end a hyprctl / swaymsg command early: no desktop's tool is handed one)
        if picture.to_string_lossy().chars().any(char::is_control) {
            return Err(Failure::Failed(
                "the picture's path has a control character".into(),
            ));
        }
        let adapter = self.adapter().ok_or(Failure::Unsupported)?;
        if detect::refused_path(adapter, picture) {
            return Err(Failure::UnsafePath);
        }
        let cmds: Vec<Cmd> = match adapter {
            Adapter::Xfce => {
                let listing = run(&Cmd {
                    program: "xfconf-query".into(),
                    args: vec!["-c".into(), "xfce4-desktop".into(), "-l".into()],
                    optional: false,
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
        cmds.iter().try_for_each(|c| match run(c) {
            Err(_) if c.optional => Ok(()),
            other => other.map(drop),
        })
    }

    fn in_use(&self) -> Option<Vec<PathBuf>> {
        let adapter = self.adapter()?;
        // ponytail: a desktop that cannot be asked (KDE, XFCE, the compositors) has one wallpaper
        // for every screen, the one just set, which the clean-up keeps as the newest copy: an empty
        // list. A gsettings desktop that fails to answer is "unknown".
        let cmds = detect::get_cmds(adapter);
        let answers: Vec<_> = cmds.iter().map(|c| (c, run(c).ok())).collect();
        detect::in_use_of(&answers)
    }
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
