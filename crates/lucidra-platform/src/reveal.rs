// SPDX-License-Identifier: GPL-3.0-or-later
//! "Show in folder" (the Viewer's error card, AC-VIEW-10; the right-click menus): the OS file
//! manager opens on the file's folder, the file selected where the platform can (Windows
//! Explorer, macOS Finder; Linux opens the folder through the desktop's default handler).
//! "Open with…" (the right-click menus, owner 2026-12-07: one row): the file opens in the OS's
//! default app for its type. User actions only; blocking (they wait for the launcher): call them
//! from a worker thread.
//!
//! No command line is ever parsed by a shell or by Explorer:
//! - Windows asks the shell itself: `ShellExecuteW("open", path)` for the default app and
//!   `SHOpenFolderAndSelectItems` for the folder (Explorer's own command line splits a name at
//!   its commas, so `a,b.png` could open or run something else);
//! - macOS and Linux run `open` / `xdg-open` with the path as ONE argument, never starting with
//!   `-` (a relative name gets `./`), and their exit status is read (xdg-open: 3 = no opener
//!   tool, 4 = no app / it failed; open: 1 = no app).
use std::path::Path;

/// Why a launch failed (each has a friendly line in the app).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The OS's opener is not there (no `xdg-open` on the PATH).
    NoLauncher,
    /// No app opens this kind of file.
    NoApp,
    /// Anything else (the file went away, the launcher said no).
    Failed,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Failure::NoLauncher => "the system's opener is missing",
            Failure::NoApp => "no app opens this kind of file",
            Failure::Failed => "the launcher failed",
        })
    }
}

/// Opens the file manager at `path` (its folder, `path` selected where possible).
pub fn show_in_folder(path: &Path) -> Result<(), Failure> {
    imp::show_in_folder(path)
}

/// Opens `path` in the OS's default app for its type.
// ponytail: the default app only (owner 2026-12-07); a list of the apps that open the type
// (Gwenview's "Open with" submenu) is a later step.
pub fn open_default(path: &Path) -> Result<(), Failure> {
    imp::open_default(path)
}

/// `path` as one argument a launcher can never read as an option (`./-x.png`, not `-x.png`).
#[cfg_attr(windows, allow(dead_code))]
fn argument(path: &Path) -> std::path::PathBuf {
    match path.is_relative() {
        true => Path::new(".").join(path),
        false => path.to_path_buf(),
    }
}

/// A launcher's exit status as a failure (`None`: it worked).
#[cfg_attr(windows, allow(dead_code))]
fn exited(code: Option<i32>, mac: bool) -> Option<Failure> {
    match (code, mac) {
        (Some(0), _) => None,
        (Some(1), true) => Some(Failure::NoApp),
        (Some(3), false) => Some(Failure::NoLauncher),
        (Some(4), false) => Some(Failure::NoApp),
        _ => Some(Failure::Failed),
    }
}

#[cfg(unix)]
mod imp {
    use super::{Failure, argument, exited};
    use std::path::Path;
    use std::process::{Command, Stdio};

    const MAC: bool = cfg!(target_os = "macos");

    /// The command that opens `path` in its default app (no shell; one argument).
    pub(super) fn default_app(path: &Path) -> Command {
        let mut c = Command::new(if MAC { "open" } else { "xdg-open" });
        c.arg(argument(path));
        c
    }

    /// The command that shows `path` in its folder.
    pub(super) fn folder(path: &Path) -> Command {
        match MAC {
            true => {
                let mut c = Command::new("open");
                c.arg("-R").arg(argument(path));
                c
            }
            false => {
                // ponytail: the folder opens without the file selected; the FileManager1 D-Bus
                // call (ShowItems) selects it, once a D-Bus client is in the tree for something
                // else.
                let folder = match path.parent() {
                    Some(p) if !p.as_os_str().is_empty() => p,
                    _ => Path::new("."),
                };
                let mut c = Command::new("xdg-open");
                c.arg(argument(folder));
                c
            }
        }
    }

    fn run(mut c: Command) -> Result<(), Failure> {
        c.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match c.status() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Failure::NoLauncher),
            Err(_) => Err(Failure::Failed),
            Ok(s) => exited(s.code(), MAC).map_or(Ok(()), Err),
        }
    }

    pub fn open_default(path: &Path) -> Result<(), Failure> {
        run(default_app(path))
    }

    pub fn show_in_folder(path: &Path) -> Result<(), Failure> {
        run(folder(path))
    }
}

#[cfg(windows)]
mod imp {
    use super::Failure;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{null, null_mut};

    /// `path` as a NUL-terminated UTF-16 string.
    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    /// COM on this (worker) thread for as long as it lives: the shell's handlers may need it.
    struct Com(bool);

    impl Com {
        fn init() -> Com {
            use windows_sys::Win32::System::Com::{
                COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
            };
            // SAFETY: no reserved pointer; plain flags.
            let hr = unsafe {
                CoInitializeEx(
                    null(),
                    (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
                )
            };
            Com(hr >= 0)
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: paired with the successful CoInitializeEx above, on this thread.
                unsafe { windows_sys::Win32::System::Com::CoUninitialize() };
            }
        }
    }

    pub fn open_default(path: &Path) -> Result<(), Failure> {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let _com = Com::init();
        let file = wide(path.as_os_str());
        let verb = wide(std::ffi::OsStr::new("open"));
        // SAFETY: both strings are NUL-terminated and live across the call; no window.
        let r = unsafe {
            ShellExecuteW(
                0,
                verb.as_ptr(),
                file.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        // (> 32: done; SE_ERR_NOASSOC 31, SE_ERR_ASSOCINCOMPLETE 27: no app for the type)
        match r {
            n if n > 32 => Ok(()),
            27 | 31 => Err(Failure::NoApp),
            _ => Err(Failure::Failed),
        }
    }

    // (windows-sys 0.52 gates these three behind a `Win32_UI_Shell_Common` feature it does not
    // define: declared here, from shell32, with the ID list kept opaque)
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHParseDisplayName(
            name: *const u16,
            bind: *mut std::ffi::c_void,
            pidl: *mut *mut std::ffi::c_void,
            want: u32,
            got: *mut u32,
        ) -> i32;
        fn SHOpenFolderAndSelectItems(
            folder: *const std::ffi::c_void,
            count: u32,
            items: *const *const std::ffi::c_void,
            flags: u32,
        ) -> i32;
        fn ILFree(pidl: *const std::ffi::c_void);
    }

    pub fn show_in_folder(path: &Path) -> Result<(), Failure> {
        let _com = Com::init();
        let file = wide(path.as_os_str());
        let mut pidl = null_mut();
        // SAFETY: a NUL-terminated name; `pidl` receives an ID list we free below.
        let hr = unsafe { SHParseDisplayName(file.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) };
        if hr < 0 || pidl.is_null() {
            return Err(Failure::Failed);
        }
        // SAFETY: `pidl` is the file's absolute ID list: its folder opens with it selected.
        let hr = unsafe { SHOpenFolderAndSelectItems(pidl, 0, null(), 0) };
        // SAFETY: allocated by SHParseDisplayName above, freed once.
        unsafe { ILFree(pidl) };
        match hr >= 0 {
            true => Ok(()),
            false => Err(Failure::Failed),
        }
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use super::Failure;
    use std::path::Path;

    pub fn open_default(_: &Path) -> Result<(), Failure> {
        Err(Failure::NoLauncher)
    }

    pub fn show_in_folder(_: &Path) -> Result<(), Failure> {
        Err(Failure::NoLauncher)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review: "Open with" hands the launcher ONE argument, never through a shell, and a name
    /// starting with `-` cannot be read as an option.
    #[cfg(unix)]
    #[test]
    fn open_default_passes_one_argument_that_is_never_an_option() {
        for name in [
            "/home/a/--help.png",
            "-x.png",
            "/m/$(touch pwned).png",
            "/m/a,b.png",
            "/m/a\nb.png",
        ] {
            let c = imp::default_app(Path::new(name));
            let program = c.get_program().to_string_lossy().into_owned();
            assert!(program == "xdg-open" || program == "open", "{program}");
            let args: Vec<_> = c.get_args().collect();
            assert_eq!(args.len(), 1, "{name}");
            let arg = args[0].to_string_lossy();
            assert!(!arg.starts_with('-'), "{arg}");
            assert!(arg.ends_with(name.trim_start_matches('/')), "{arg}");
        }
        let f = imp::folder(Path::new("-dir/-x.png"));
        assert!(
            f.get_args()
                .all(|a| a == "-R" || !a.to_string_lossy().starts_with('-'))
        );
    }

    /// Review: a launcher's failure is told apart (no opener, no app, other), never dropped.
    #[test]
    fn exit_codes_become_failures() {
        assert_eq!(exited(Some(0), false), None);
        assert_eq!(exited(Some(3), false), Some(Failure::NoLauncher));
        assert_eq!(exited(Some(4), false), Some(Failure::NoApp));
        assert_eq!(exited(Some(2), false), Some(Failure::Failed));
        assert_eq!(exited(Some(1), true), Some(Failure::NoApp));
        assert_eq!(
            exited(None, false),
            Some(Failure::Failed),
            "killed by a signal"
        );
    }
}
