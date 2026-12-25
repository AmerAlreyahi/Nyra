// SPDX-License-Identifier: GPL-3.0-or-later
//! OS guards of a helper process: the memory cap, the parent-death kill, the Windows job object,
//! and the private directory a parent-owned temp file lives in.
use std::fs::File;
use std::path::{Path, PathBuf};

#[cfg(windows)]
use std::process::Child;

/// A name nobody can guess (`RandomState` is seeded from the OS per process; the clock varies it
/// per call), for temp files and folders.
pub fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    h.finish()
}

/// A new empty file the owner alone can use (`create_new`, 0600): the parent makes it, the helper
/// only opens it ([`open_for_write`]).
pub fn create_private_file(path: &Path) -> std::io::Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map(|_| ())
}

/// `<temp>/<name>-<uid>`: created 0700 and verified to be ours and not group/world
/// accessible (a pre-planted directory or symlink is refused). Files left by a killed app (older
/// than ten minutes, or named for a pid that is gone) are swept once per process, when the first
/// helper starts or the first temp file is made.
pub fn private_dir(name: &str) -> std::io::Result<PathBuf> {
    #[cfg(unix)]
    let name = format!("{name}-{}", unsafe { libc::geteuid() });
    // ponytail: %TEMP% is already per-user on Windows; no ACL check. Add one if %TEMP% ever
    // points at a shared folder.
    #[cfg(not(unix))]
    let name = name.to_string();
    let dir = std::env::temp_dir().join(name);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        // symlink_metadata: a symlink planted at the directory name is not followed.
        let md = std::fs::symlink_metadata(&dir)?;
        let ours = md.uid() == unsafe { libc::geteuid() };
        if !md.is_dir() || !ours || md.mode() & 0o077 != 0 {
            return Err(std::io::Error::other(
                "helper temp directory is not private",
            ));
        }
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(&dir)?;
    // (once per directory: RAW and frame grabs each have their own)
    static SWEPT: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    let first = {
        let mut swept = SWEPT.lock().unwrap_or_else(|e| e.into_inner());
        let first = !swept.contains(&dir);
        if first {
            swept.push(dir.clone());
        }
        first
    };
    if first {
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
    }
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
pub fn open_for_write(path: &Path) -> std::io::Result<File> {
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

/// Caps the helper's own memory at `limit` bytes (Linux, macOS; Windows has the job object).
pub fn install_process_guards(limit: u64) {
    #[cfg(target_os = "linux")]
    unsafe {
        // No PR_SET_PDEATHSIG: Linux ties it to the parent's SPAWNING THREAD, so a pool thread
        // that exits would kill a healthy helper mid-request. The watchdog (parent changed) ends
        // an orphan within 200 ms instead (round 3, finding 10).
        let rlim = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let _ = libc::setrlimit(libc::RLIMIT_AS, &rlim);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        // RLIMIT_DATA misses mmap'd memory on macOS, so it only catches the brk heap; the watchdog
        // ([`spawn_watchdog`]) enforces the real cap by sampling the task footprint.
        let rlim = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let _ = libc::setrlimit(libc::RLIMIT_DATA, &rlim);
    }
    let _ = limit;
}

/// Writes `line` to `sink` the first time only for this `once` (no secrets in the text).
pub fn note_once(once: &std::sync::Once, sink: &mut impl std::io::Write, line: &str) {
    once.call_once(|| {
        let _ = writeln!(sink, "{line}");
    });
}

/// Said once per run when the Windows job object could not be set up for a helper.
// ponytail: without the job the helper has no memory cap and is not killed with the app; the idle
// exit (30 s) and the 5/15 s request timeouts still bound it. Fail the spawn instead if CI or a
// report shows the job failing on a supported Windows.
#[cfg(windows)]
pub fn warn_no_job(name: &str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    note_once(
        &ONCE,
        &mut std::io::stderr(),
        &format!(
            "nyra: the {name} helper runs without a Windows job object (no memory cap, not killed with the app)"
        ),
    );
}

#[cfg(windows)]
pub struct WinJob(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for WinJob {}

#[cfg(windows)]
impl WinJob {
    pub fn assign(child: &Child, mem_limit: u64) -> Option<WinJob> {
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

/// This process's physical footprint in bytes (what Activity Monitor shows as "Memory"): dirty and
/// compressed pages, not address space, so a lazy allocation nobody touches does not count.
#[cfg(target_os = "macos")]
fn footprint() -> Option<u64> {
    // SAFETY: `proc_pid_rusage` fills a `rusage_info_v2` for our own pid and is given exactly one.
    unsafe {
        let mut info: libc::rusage_info_v2 = std::mem::zeroed();
        let ok =
            libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V2, (&raw mut info).cast());
        (ok == 0).then_some(info.ri_phys_footprint)
    }
}

static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

pub fn millis_since_start() -> u64 {
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

/// Exits the helper when its parent has changed (it died; the helper was re-parented), when a
/// request has run past `deadline_ms` (`started` is the request start in ms + 1, 0 idle), or, on
/// macOS only, when its footprint is over `mem_limit`.
///
/// It sleeps (parked, no wake-ups) while no request runs; the caller unparks it at each request
/// start. An idle helper is covered by stdin closing when the parent dies and by the idle exit.
pub fn spawn_watchdog(
    started: &'static std::sync::atomic::AtomicU64,
    deadline_ms: u64,
    mem_limit: u64,
) -> Option<std::thread::Thread> {
    // macOS has no hard cap (see `install_process_guards`): while a request runs the footprint is
    // sampled every 50 ms and the helper exits over the limit (an idle helper allocates nothing)
    #[cfg(target_os = "macos")]
    const TICK: u64 = 50;
    #[cfg(not(target_os = "macos"))]
    const TICK: u64 = 200;
    let _ = mem_limit;
    #[cfg(unix)]
    let parent = unsafe { libc::getppid() };
    millis_since_start();
    std::thread::Builder::new()
        .name("lucidra-helper-watchdog".into())
        .spawn(move || {
            loop {
                if started.load(std::sync::atomic::Ordering::Relaxed) == 0 {
                    std::thread::park();
                    continue;
                }
                std::thread::sleep(std::time::Duration::from_millis(TICK));
                #[cfg(target_os = "macos")]
                if footprint().is_some_and(|f| f > mem_limit) {
                    std::process::exit(2);
                }
                #[cfg(unix)]
                if unsafe { libc::getppid() } != parent {
                    std::process::exit(0);
                }
                let s = started.load(std::sync::atomic::Ordering::Relaxed);
                if s != 0 && millis_since_start() + 1 > s + deadline_ms {
                    std::process::exit(2);
                }
            }
        })
        .ok()
        .map(|h| h.thread().clone())
}

/// Lowers the current thread's scheduling (and on Linux I/O) priority to idle/background.
pub fn lower_thread_priority() {
    #[cfg(target_os = "linux")]
    unsafe {
        let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 19);
        // IOPRIO_WHO_PROCESS = 1, IOPRIO_CLASS_IDLE = 3 (shifted by 13)
        let _ = libc::syscall(libc::SYS_ioprio_set, 1i32, 0i32, 3i32 << 13);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        let _ = libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_BACKGROUND, 0);
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_IDLE,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE);
    }
}
