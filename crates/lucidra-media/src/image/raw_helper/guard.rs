// SPDX-License-Identifier: GPL-3.0-or-later
//! OS guards of the `lucidra-raw` helper: the memory cap, the parent-death kill, the Windows
//! job object, and the parent-owned temp file for large pixel buffers.
#[cfg(unix)]
use super::mem_limit_bytes;
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::image::decode::Error;
#[cfg(windows)]
use std::process::Child;

/// Parent-owned temp file for one large pixel buffer. Created by the parent with `create_new`
/// (0600) under an unpredictable name inside a per-user private directory (0700, owner checked),
/// and ALWAYS unlinked on drop (even on crash, OOM, or timeout). The helper only opens it.
pub(super) struct TempGuard(pub(super) PathBuf);

impl TempGuard {
    pub(super) fn new() -> Result<Self, Error> {
        let dir = private_dir()?;
        let rand = {
            use std::hash::{BuildHasher, Hasher};
            // RandomState is seeded from OS entropy per process; mix the clock for per-call variety.
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos()),
            );
            h.finish()
        };
        // The owner's pid leads the name: the sweep removes the files of a pid that is gone.
        let path = dir.join(format!("{}-{rand:016x}.rgba", std::process::id()));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(&path).map_err(|e| Error::Io(e.to_string()))?;
        Ok(Self(path))
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `<temp>/lucidra-raw-<uid>`: created 0700 and verified to be ours and not group/world
/// accessible (a pre-planted directory or symlink is refused). Files left by a killed app (older
/// than ten minutes, or named for a pid that is gone) are swept once per process, when the first
/// helper starts or the first temp file is made.
pub(super) fn private_dir() -> Result<PathBuf, Error> {
    #[cfg(unix)]
    let name = format!("lucidra-raw-{}", unsafe { libc::geteuid() });
    // ponytail: %TEMP% is already per-user on Windows; no ACL check. Add one if %TEMP% ever
    // points at a shared folder.
    #[cfg(not(unix))]
    let name = "lucidra-raw".to_string();
    let dir = std::env::temp_dir().join(name);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Error::Io(e.to_string())),
        }
        // symlink_metadata: a symlink planted at the directory name is not followed.
        let md = std::fs::symlink_metadata(&dir).map_err(|e| Error::Io(e.to_string()))?;
        let ours = md.uid() == unsafe { libc::geteuid() };
        if !md.is_dir() || !ours || md.mode() & 0o077 != 0 {
            return Err(Error::Io("RAW temp directory is not private".into()));
        }
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(&dir).map_err(|e| Error::Io(e.to_string()))?;
    static SWEEP: std::sync::Once = std::sync::Once::new();
    SWEEP.call_once(|| {
        let old = std::time::Duration::from_secs(600);
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let aged = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > old));
            let owner_gone = e
                .file_name()
                .to_str()
                .and_then(|n| n.split('-').next()?.parse::<u32>().ok())
                .is_some_and(|pid| !pid_alive(pid));
            if aged || owner_gone {
                let _ = std::fs::remove_file(e.path());
            }
        }
    });
    Ok(dir)
}

/// Whether process `pid` still exists (another running Lucidra's files are not swept).
#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    // signal 0 only checks: EPERM means it exists but is not ours.
    let Ok(p) = i32::try_from(pid) else {
        return false;
    };
    let exists = unsafe { libc::kill(p, 0) } == 0;
    exists || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}
// ponytail: no pid check on Windows (the age rule alone sweeps); OpenProcess + GetExitCodeProcess
// if leftovers there are ever seen.
#[cfg(not(unix))]
fn pid_alive(_pid: u32) -> bool {
    true
}

/// The helper's side: opens the parent-created file for writing. Never creates, truncates, or
/// follows a symlink (`O_NOFOLLOW`; on Windows a reparse point is refused), and insists on a
/// regular file.
pub(super) fn open_for_write(path: &Path) -> std::io::Result<File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    // ponytail: Windows checks the reparse point before opening (a race remains inside the
    // private %TEMP%); use FILE_FLAG_OPEN_REPARSE_POINT if that directory can ever be shared.
    #[cfg(windows)]
    if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(std::io::Error::other("refusing a symlink"));
    }
    let f = opts.open(path)?;
    if !f.metadata()?.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    Ok(f)
}

// --- OS process guards (memory cap + parent-death kill) ---

pub(super) fn install_process_guards() {
    #[cfg(target_os = "linux")]
    unsafe {
        // No PR_SET_PDEATHSIG: Linux ties it to the parent's SPAWNING THREAD, so a pool thread
        // that exits would kill a healthy helper mid-request. The watchdog (parent changed) ends
        // an orphan within 200 ms instead (round 3, finding 10).
        let limit = mem_limit_bytes();
        let rlim = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let _ = libc::setrlimit(libc::RLIMIT_AS, &rlim);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        // ponytail: macOS does not enforce RLIMIT_DATA for mmap, so a looping hostile file can
        // still grow ~2 GB/s until the 5 s timeout kills it; sample the task footprint in the
        // watchdog and exit over the cap when a macOS machine shows it matters.
        let limit = mem_limit_bytes();
        let rlim = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let _ = libc::setrlimit(libc::RLIMIT_DATA, &rlim);
    }
}

/// Writes `line` to `sink` the first time only for this `once` (no secrets in the text).
#[cfg(any(windows, test))]
pub(super) fn note_once(once: &std::sync::Once, sink: &mut impl std::io::Write, line: &str) {
    once.call_once(|| {
        let _ = writeln!(sink, "{line}");
    });
}

/// Said once per run when the Windows job object could not be set up for the helper.
// ponytail: without the job the helper has no memory cap and is not killed with the app; the idle
// exit (30 s) and the 5/15 s request timeouts still bound it. Fail the spawn instead if CI or a
// report shows the job failing on a supported Windows.
#[cfg(windows)]
pub(super) fn warn_no_job() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    note_once(
        &ONCE,
        &mut std::io::stderr(),
        "lucidra: the RAW helper runs without a Windows job object (no memory cap, not killed with the app)",
    );
}

#[cfg(windows)]
pub(super) struct WinJob(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for WinJob {}

#[cfg(windows)]
impl WinJob {
    pub(super) fn assign(child: &Child, mem_limit: u64) -> Option<WinJob> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job == 0 {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
            info.ProcessMemoryLimit = mem_limit as usize;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                windows_sys::Win32::Foundation::CloseHandle(job);
                return None;
            }
            let proc_handle = child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
            if AssignProcessToJobObject(job, proc_handle) == 0 {
                windows_sys::Win32::Foundation::CloseHandle(job);
                return None;
            }
            Some(WinJob(job))
        }
    }
}

#[cfg(windows)]
impl Drop for WinJob {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

/// Longest a single request may run inside the helper before it exits on its own (above the
/// parent's own longest timeout, so the parent normally acts first; this is the net when the
/// parent is hung or gone).
const SELF_DEADLINE_MS: u64 = 30_000;

static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

pub(super) fn millis_since_start() -> u64 {
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

/// Exits the helper when its parent has changed (it died; the helper was re-parented) or when a
/// request has run past [`SELF_DEADLINE_MS`] (`started` is the request start in ms + 1, 0 idle).
///
/// It sleeps (parked, no wake-ups) while no request runs; the caller unparks it at each request
/// start. An idle helper is covered by stdin closing when the parent dies and by the idle exit.
pub(super) fn spawn_watchdog(
    started: &'static std::sync::atomic::AtomicU64,
) -> Option<std::thread::Thread> {
    #[cfg(unix)]
    let parent = unsafe { libc::getppid() };
    millis_since_start();
    std::thread::Builder::new()
        .name("lucidra-raw-watchdog".into())
        .spawn(move || {
            loop {
                if started.load(std::sync::atomic::Ordering::Relaxed) == 0 {
                    std::thread::park();
                    continue;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
                #[cfg(unix)]
                if unsafe { libc::getppid() } != parent {
                    std::process::exit(0);
                }
                let s = started.load(std::sync::atomic::Ordering::Relaxed);
                if s != 0 && millis_since_start() + 1 > s + SELF_DEADLINE_MS {
                    std::process::exit(2);
                }
            }
        })
        .ok()
        .map(|h| h.thread().clone())
}
