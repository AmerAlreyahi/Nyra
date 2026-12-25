// SPDX-License-Identifier: GPL-3.0-or-later
//! One question to yt-dlp: started without the user's own settings for it, bounded in time, memory and words,
//! and gone with everything it started when it is stopped.
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::{Film, Trouble};

const LONGEST: Duration = Duration::from_secs(60);
/// More words than any answer has.
const MOST: u64 = 8 << 20;
#[cfg(windows)]
const MEMORY: u64 = 1 << 30;

/// What the helper needs of this program's environment: a folder for its files, and the way out.
const KEEPS: [&str; 17] = [
    "SystemRoot",
    "SystemDrive",
    "TEMP",
    "TMP",
    "TMPDIR",
    "HOME",
    "USERPROFILE",
    "LANG",
    "SSL_CERT_FILE",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "no_proxy",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
];

/// The running helper; dropping it ends it and what it started.
struct Running {
    child: Child,
    #[cfg(windows)]
    _job: Option<lucidra_core::helper::guard::WinJob>,
}

impl Drop for Running {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Ok(group) = i32::try_from(self.child.id()) {
            // SAFETY: the child leads a process group of its own (`process_group(0)`) and was not waited for
            // unless it ended, when nothing or only what it left behind is in the group.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `program`'s answer about the page `at`.
pub(super) fn ask(
    program: &Path,
    args: &[String],
    at: &str,
    stop: &AtomicBool,
) -> Result<String, Trouble> {
    let mut cmd = Command::new(program);
    cmd.args([
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-cache-dir",
        "--no-js-runtimes",
        "--no-progress",
        "--encoding",
        "utf-8",
        "--socket-timeout",
        "15",
    ])
    .args(args)
    .args(["--", at])
    .env_clear()
    .envs(KEEPS.iter().filter_map(|k| Some((k, std::env::var_os(k)?))))
    .current_dir(std::env::temp_dir())
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    // (no console window)
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let broken = |e: std::io::Error| Trouble::Broken(format!("the helper did not start: {e}"));
    let child = cmd.spawn().map_err(broken)?;
    let mut run = Running {
        #[cfg(windows)]
        _job: lucidra_core::helper::guard::WinJob::assign(&child, MEMORY),
        child,
    };
    let (out, err) = (run.child.stdout.take(), run.child.stderr.take());
    std::thread::scope(|s| {
        let out = s.spawn(move || words(out));
        let err = s.spawn(move || words(err));
        let began = Instant::now();
        let ended = loop {
            if stop.load(Ordering::Relaxed) {
                break Err(Trouble::Stopped);
            }
            match run.child.try_wait() {
                Ok(Some(status)) => break Ok(status.success()),
                Ok(None) if began.elapsed() > LONGEST => {
                    break Err(Trouble::Offline("no answer in time".into()));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                Err(e) => break Err(broken(e)),
            }
        };
        // (ends what is left, so that the two readers end)
        drop(run);
        let (out, err) = (
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        );
        match ended? {
            true => Ok(out),
            false => Err(trouble(&err)),
        }
    })
}

fn words(from: Option<impl Read>) -> String {
    let mut all = Vec::new();
    if let Some(from) = from {
        let _ = from.take(MOST).read_to_end(&mut all);
    }
    String::from_utf8_lossy(&all).into_owned()
}

/// What the helper's last error means.
pub(super) fn trouble(said: &str) -> Trouble {
    let line = said.lines().rev().find_map(|l| l.strip_prefix("ERROR: "));
    let line = super::name(line.or(said.lines().last()).unwrap_or("no words"));
    // ("[youtube] <id>: Private video …": the name of the video is not the reason)
    let why = line.split_once(": ").filter(|_| line.starts_with('['));
    let why = why.map_or(line.as_str(), |(_, w)| w).to_string();
    let low = why.to_lowercase();
    let has = |some: &[&str]| some.iter().any(|w| low.contains(w));
    if has(&[
        "getaddrinfo",
        "name resolution",
        "timed out",
        "unreachable",
        "failed to resolve",
        "connection refused",
        "transporterror",
    ]) {
        Trouble::Offline(why)
    } else if has(&["not a bot"]) {
        Trouble::Broken(why)
    } else if has(&[
        "private video",
        "has been removed",
        "unavailable",
        "not available",
        "premieres",
        "will begin",
        "unviewable",
        "does not exist",
        "terminated",
    ]) {
        Trouble::Gone(why)
    } else if has(&["sign in", "members", "inappropriate", "log in", "age"]) {
        Trouble::SignIn(why)
    } else {
        Trouble::Broken(why)
    }
}

/// YouTube gives these addresses to this program: two bytes from the middle of each are asked for (some serve
/// the first part alone). One it cannot tell of (the net is slow) is left for the player to say.
pub(super) fn answers(film: &Film) -> bool {
    let agent = crate::web::agent();
    let given = |url: &str| {
        let middle = film.file(url).map_or(0, |f| f.size / 2);
        let asked = agent
            .get(url)
            .config()
            .max_redirects(5)
            .max_redirects_will_error(false)
            .timeout_global(Some(Duration::from_secs(5)))
            .build()
            .header("User-Agent", &film.agent)
            .header("Range", format!("bytes={middle}-{}", middle + 1))
            .call();
        asked.map_or(true, |r| r.status().as_u16() < 400)
    };
    std::thread::scope(|s| {
        let sound = (film.sound.as_deref()).map(|u| s.spawn(move || given(u)));
        given(&film.url) && sound.is_none_or(|t| t.join().unwrap_or(true))
    })
}
