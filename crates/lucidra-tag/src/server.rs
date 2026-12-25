// SPDX-License-Identifier: GPL-3.0-or-later
//! The helper process (`nyra --tag-helper --cache <dir> --models <dir>`, ADR 0022 §1–4). Entered
//! in `main()` before iced, wgpu or the single-instance start. The loop, the cancel, the idle
//! exit and the guards are `lucidra_core::helper::server`; this adds the lowest priority, the
//! thumbnail-only reads and the tagging.
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use lucidra_core::helper::server::{self as shared, Spec};

use crate::cats;
use crate::face::Faces;
use crate::pe::Pe;
use crate::phash;
use crate::thumb::{self, Refusal};
use crate::wire::{self, Code, Info, Op, Reply};

/// A request running this long ends the helper (above the app's 10 s timeout).
const SELF_DEADLINE_MS: u64 = 30_000;

/// Lowers this process to the lowest CPU and I/O priority the OS has (ADR 0022 §2). The first
/// thing the helper does; a failure leaves the helper at normal priority (nothing else to do).
pub fn lower_priority() {
    #[cfg(unix)]
    // SAFETY: plain syscalls on this process.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 19);
    }
    #[cfg(target_os = "linux")]
    // SAFETY: ioprio_set(IOPRIO_WHO_PROCESS, 0 = this process, class IDLE in the high bits).
    unsafe {
        libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
    }
    #[cfg(target_os = "macos")]
    {
        // (IOPOL_TYPE_DISK = 1, IOPOL_SCOPE_PROCESS = 0, IOPOL_THROTTLE = 3 of <sys/resource.h>)
        unsafe extern "C" {
            fn setiopolicy_np(iotype: i32, scope: i32, policy: i32) -> i32;
        }
        // SAFETY: a libSystem call with plain integers.
        unsafe {
            setiopolicy_np(1, 0, 3);
        }
    }
    #[cfg(windows)]
    // SAFETY: Win32 calls on this process's own pseudo handle.
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, IDLE_PRIORITY_CLASS, PROCESS_MODE_BACKGROUND_BEGIN, SetPriorityClass,
        };
        let me = GetCurrentProcess();
        SetPriorityClass(me, IDLE_PRIORITY_CLASS);
        // (also lowers the I/O and memory priority)
        SetPriorityClass(me, PROCESS_MODE_BACKGROUND_BEGIN);
    }
}

fn info() -> Info {
    let mut i = Info {
        nice: 0,
        io_class: 0,
        threads: 0,
        idle_class: false,
    };
    #[cfg(unix)]
    // SAFETY: reads this process's priority.
    unsafe {
        i.nice = libc::getpriority(libc::PRIO_PROCESS, 0);
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: ioprio_get(IOPRIO_WHO_PROCESS, this process).
        let v = unsafe { libc::syscall(libc::SYS_ioprio_get, 1, 0) };
        i.io_class = if v < 0 { 0 } else { (v as u32) >> 13 };
        i.threads = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find_map(|l| l.strip_prefix("Threads:")?.trim().parse().ok())
            })
            .unwrap_or(0);
    }
    #[cfg(windows)]
    // SAFETY: reads this process's priority class.
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetPriorityClass, IDLE_PRIORITY_CLASS,
        };
        i.idle_class = GetPriorityClass(GetCurrentProcess()) == IDLE_PRIORITY_CLASS;
    }
    i
}

/// `--cache <dir> --models <dir>` from the helper's arguments.
fn dirs(args: impl Iterator<Item = String>) -> (Option<PathBuf>, Option<PathBuf>) {
    let (mut cache, mut models) = (None, None);
    let mut args = args;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--cache" => cache = args.next().map(PathBuf::from),
            "--models" => models = args.next().map(PathBuf::from),
            _ => {}
        }
    }
    (cache, models)
}

#[cfg(feature = "testing")]
fn hook(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}
#[cfg(not(feature = "testing"))]
fn hook(_name: &str) -> Option<String> {
    None
}

fn idle_exit() -> Duration {
    hook("LUCIDRA_TAG_IDLE_MS")
        .and_then(|v| v.parse().ok())
        .map_or(Duration::from_secs(30), Duration::from_millis)
}

/// Runs the helper until stdin closes. Never returns.
pub fn serve(args: impl Iterator<Item = String>) -> ! {
    lower_priority();
    let (cache, models_dir) = dirs(args);
    let root = cache.as_deref().and_then(thumb::root);
    let spec = Spec {
        hello: wire::encode_hello,
        mem_limit: || 1 << 30,
        idle_exit,
        max_frame: wire::MAX_FRAME,
        self_deadline_ms: SELF_DEADLINE_MS,
        on_exit: || {},
    };
    let mut pe: Option<Pe> = None;
    let mut fm: Option<Faces> = None;
    shared::serve(&spec, move |buf: &[u8], _w: &mut dyn Write| {
        let Some(req) = wire::decode_request(buf) else {
            return wire::encode_reply(
                0,
                &Reply::Err {
                    code: Code::Refused,
                    message: "malformed request".into(),
                },
            );
        };
        let reply = match req.op {
            Op::Info => Reply::Info(info()),
            Op::Tag {
                thumb,
                old_phash,
                want,
                hi,
            } => tag(
                root.as_deref(),
                models_dir.as_deref(),
                &mut pe,
                &mut fm,
                req.id,
                &thumb,
                old_phash,
                want,
                hi,
            ),
        };
        wire::encode_reply(req.id, &reply)
    })
}

fn err(code: Code, message: impl Into<String>) -> Reply {
    Reply::Err {
        code,
        message: message.into(),
    }
}

#[allow(clippy::too_many_arguments)] // (one request's parts, as the server hands them over)
fn tag(
    root: Option<&std::path::Path>,
    models_dir: Option<&std::path::Path>,
    pe: &mut Option<Pe>,
    fm: &mut Option<Faces>,
    id: u64,
    path: &std::path::Path,
    old_phash: Option<u64>,
    want: u8,
    hi: Option<(PathBuf, u32)>,
) -> Reply {
    let Some(root) = root else {
        return err(Code::Refused, "no cache folder");
    };
    let rgba = match thumb::read(root, path) {
        Ok(p) => p,
        Err(Refusal::Outside) => return err(Code::Refused, "outside the cache"),
        Err(Refusal::Unreadable(m)) => return err(Code::Unreadable, m),
    };
    #[cfg(feature = "testing")]
    test_hooks(path);
    let phash = phash::hash(&rgba.pixels, rgba.width, rgba.height);
    if old_phash.is_some_and(|old| phash::distance(old, phash) <= phash::SAME_WITHIN) {
        return Reply::Unchanged { phash };
    }
    if shared::cancelled(id) {
        return err(Code::Unreadable, "cancelled");
    }
    let mut tags = Vec::new();
    let mut faces = Vec::new();
    #[cfg(feature = "testing")]
    let fake_on = hook("LUCIDRA_TAG_FAKE").is_some();
    #[cfg(not(feature = "testing"))]
    let fake_on = false;
    if want & wire::WANT_CATEGORIES != 0 {
        if fake_on {
            #[cfg(feature = "testing")]
            {
                tags = fake(&rgba.pixels);
            }
        } else {
            if pe.is_none() {
                let Some(dir) = models_dir else {
                    return err(Code::Model, "no models folder");
                };
                match Pe::load(dir) {
                    Ok(m) => *pe = Some(m),
                    Err(m) => return err(Code::Model, m),
                }
            }
            let Some(pe) = pe.as_ref() else {
                return err(Code::Model, "model not loaded");
            };
            match pe.embed(&rgba) {
                Ok(e) => tags = cats::table().score(&e),
                Err(m) => return err(Code::Unreadable, m),
            }
        }
    }
    if want & wire::WANT_FACES != 0 {
        if fake_on {
            #[cfg(feature = "testing")]
            {
                faces = crate::face::fake(&rgba.pixels);
            }
        } else {
            if fm.is_none() {
                let Some(dir) = models_dir else {
                    return err(Code::Model, "no models folder");
                };
                match Faces::load(dir) {
                    Ok(m) => *fm = Some(m),
                    // ("faces: " tells the driver which pack to ask for again)
                    Err(m) => return err(Code::Model, format!("faces: {m}")),
                }
            }
            let Some(f) = fm.as_ref() else {
                return err(Code::Model, "model not loaded");
            };
            // (a larger cached rendition, when there is one, is where faces are aligned from)
            let big = hi.and_then(|(p, side)| thumb::read_at(root, &p, side).ok());
            match f.find(&rgba, big.as_ref()) {
                Ok(v) => faces = v,
                Err(m) => return err(Code::Unreadable, m),
            }
        }
    }
    Reply::Tagged { phash, tags, faces }
}

/// A made-up answer from the picture's first pixels (the test hooks' fake model): the same
/// picture, the same categories.
#[cfg(feature = "testing")]
fn fake(pixels: &[u8]) -> Vec<crate::wire::Scored> {
    let t = cats::table();
    let n = pixels
        .iter()
        .take(64)
        .map(|&b| usize::from(b))
        .sum::<usize>();
    vec![crate::wire::Scored {
        id: t.ids[n % t.ids.len()].clone(),
        score: 0.5,
    }]
}

/// Planted failures and delays, by a substring of the thumbnail's path (testing builds only).
#[cfg(feature = "testing")]
fn test_hooks(path: &std::path::Path) {
    let name = path.to_string_lossy();
    if let Some(ms) = hook("LUCIDRA_TAG_DELAY_MS").and_then(|v| v.parse().ok()) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    if hook("LUCIDRA_TAG_CRASH_ON").is_some_and(|s| name.contains(&s)) {
        std::process::abort();
    }
    if hook("LUCIDRA_TAG_HANG_ON").is_some_and(|s| name.contains(&s)) {
        std::thread::sleep(Duration::from_secs(3600));
    }
}
