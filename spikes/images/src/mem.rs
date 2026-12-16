//! Memory probes: peak RSS (OS) and peak Rust heap (counting allocator).
//! RSS includes C libraries (libheif, dav1d); the heap counter sees Rust allocations only.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static CUR: AtomicU64 = AtomicU64::new(0);
static PEAK: AtomicU64 = AtomicU64::new(0);

pub struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            let now = CUR.fetch_add(l.size() as u64, Relaxed) + l.size() as u64;
            PEAK.fetch_max(now, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        CUR.fetch_sub(l.size() as u64, Relaxed);
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            let now = CUR.fetch_add(l.size() as u64, Relaxed) + l.size() as u64;
            PEAK.fetch_max(now, Relaxed);
        }
        p
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            if new >= l.size() {
                let now = CUR.fetch_add((new - l.size()) as u64, Relaxed) + (new - l.size()) as u64;
                PEAK.fetch_max(now, Relaxed);
            } else {
                CUR.fetch_sub((l.size() - new) as u64, Relaxed);
            }
        }
        q
    }
}

/// Peak heap measured from the last reset, relative to the heap in use at reset.
pub fn reset_heap_peak() {
    PEAK.store(CUR.load(Relaxed), Relaxed);
}
pub fn heap_peak_bytes() -> u64 {
    PEAK.load(Relaxed)
}

#[cfg(target_os = "linux")]
pub fn current_rss_bytes() -> u64 {
    // /proc/self/statm: size resident ... (pages)
    let s = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: u64 = s
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    pages * unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64
}

#[cfg(all(unix, not(target_os = "linux")))]
pub fn current_rss_bytes() -> u64 {
    // No cheap "current RSS" without mach APIs; peak-so-far is a fine baseline at startup.
    peak_rss_bytes()
}

#[cfg(unix)]
pub fn peak_rss_bytes() -> u64 {
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) };
    let v = ru.ru_maxrss as u64;
    if cfg!(target_os = "macos") {
        v
    } else {
        v * 1024
    }
}

#[cfg(windows)]
fn counters() -> windows_sys::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c
}

#[cfg(windows)]
pub fn current_rss_bytes() -> u64 {
    counters().WorkingSetSize as u64
}

#[cfg(windows)]
pub fn peak_rss_bytes() -> u64 {
    counters().PeakWorkingSetSize as u64
}
