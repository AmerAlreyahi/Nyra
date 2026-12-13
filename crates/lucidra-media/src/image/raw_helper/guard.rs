// SPDX-License-Identifier: GPL-3.0-or-later
//! OS guards of the `lucidra-raw` helper: the memory cap, the parent-death kill, the Windows
//! job object, and the parent-owned temp file for large pixel buffers.
#[cfg(unix)]
use super::mem_limit_bytes;
use std::path::PathBuf;
#[cfg(windows)]
use std::process::Child;

/// Parent-owned temp file path that is ALWAYS unlinked on drop (even on crash, OOM, or timeout).
pub(super) struct TempGuard(pub(super) PathBuf);

impl TempGuard {
    pub(super) fn new(req_id: u64) -> Self {
        let name = format!("lucidra-raw-{}-{req_id}.rgba", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// --- OS process guards (memory cap + parent-death kill) ---

pub(super) fn install_process_guards() {
    #[cfg(target_os = "linux")]
    unsafe {
        // Die immediately if parent exits or is killed (no orphaned helper).
        let _ = libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        let limit = mem_limit_bytes();
        let rlim = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let _ = libc::setrlimit(libc::RLIMIT_AS, &rlim);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        // Best-effort data segment cap (modern macOS ignores RLIMIT_AS).
        let limit = mem_limit_bytes();
        let rlim = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        let _ = libc::setrlimit(libc::RLIMIT_DATA, &rlim);
    }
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
