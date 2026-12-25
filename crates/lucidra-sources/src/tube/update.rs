// SPDX-License-Identifier: GPL-3.0-or-later
//! A newer yt-dlp, for when YouTube changed since this Nyra was made (AC-YT-7): the project's own one-file
//! build, checked against its release's list, which the project's own key signed; kept with Nyra's data.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

const HOME: &str = "https://github.com/yt-dlp/yt-dlp/releases";
const AGAIN: Duration = Duration::from_secs(6 * 60 * 60);
const MOST: u64 = 96 << 20;
const DAY: u64 = 24 * 60 * 60;

/// The name of this system's build. (Linux on ARM has one too, but Nyra is not made for it.)
const BUILD: &str = if cfg!(windows) {
    "yt-dlp.exe"
} else if cfg!(target_os = "macos") {
    "yt-dlp_macos"
} else {
    "yt-dlp_linux"
};

/// Where the newer one is kept.
pub fn folder(data: &Path) -> PathBuf {
    data.join("tube")
}

/// The version written beside a yt-dlp ("2026.12.12"); nothing for none.
pub(super) fn version(dir: &Path) -> Vec<u32> {
    let text = std::fs::read_to_string(dir.join("version")).unwrap_or_default();
    numbers(text.trim()).unwrap_or_default()
}

fn numbers(v: &str) -> Option<Vec<u32>> {
    v.split('.').map(|n| n.parse().ok()).collect()
}

/// Fetches a yt-dlp newer than `tool`'s into `data`. `false`: there is none, or it could not be had.
pub fn fetch(tool: &super::Tool, data: &Path, stop: &AtomicBool) -> bool {
    static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if asked.is_some_and(|at| at.elapsed() < AGAIN) {
            return false;
        }
        *asked = Some(Instant::now());
    }
    let have = version(tool.program.parent().unwrap_or(Path::new("")));
    from(HOME, &have, &folder(data), super::signed::when, stop).is_some()
}

/// [`fetch`] from the releases at `home`; `signed` says when the project signed a list (`None`: it did not).
pub(super) fn from(
    home: &str,
    have: &[u32],
    to: &Path,
    signed: fn(&[u8], &[u8]) -> Option<u64>,
    stop: &AtomicBool,
) -> Option<()> {
    let agent = crate::web::agent();
    // (GitHub answers "latest" with the way to its newest release)
    let latest = agent.get(format!("{home}/latest")).call().ok()?;
    let at = latest.headers().get("location")?.to_str().ok()?;
    let tag = at.rsplit('/').next()?;
    if numbers(tag)?.as_slice() <= have {
        return None;
    }
    let get = |file: &str| {
        let r = agent
            .get(format!("{home}/download/{tag}/{file}"))
            .config()
            .max_redirects(5)
            .build()
            .call()
            .ok()?;
        (r.status() == 200).then(|| r.into_body().into_reader())
    };
    let small = |file: &str| {
        let mut all = Vec::new();
        get(file)?.take(64 << 10).read_to_end(&mut all).ok()?;
        Some(all)
    };
    let (sums, by) = (small("SHA2-256SUMS")?, small("SHA2-256SUMS.sig")?);
    // The list names no version: an old one, truly signed, must not pass for a new release.
    let (y, m, d) = lucidra_core::remote::civil((signed(&sums, &by)? / DAY + 1) as i64);
    let named = numbers(tag)?;
    if named.iter().take(3).gt([y as u32, m, d].iter()) {
        return None;
    }
    let sums = String::from_utf8(sums).ok()?;
    let want = sum_of(&sums, BUILD)?;
    std::fs::create_dir_all(to).ok()?;
    let new = to.join("new");
    let kept = (|| {
        crate::web::save(get(BUILD)?, &new, MOST, &|| stop.load(Ordering::Relaxed)).ok()?;
        let mut hash = Sha256::new();
        let mut file = std::fs::File::open(&new).ok()?;
        let mut chunk = vec![0; 128 << 10];
        loop {
            match file.read(&mut chunk).ok()? {
                0 => break,
                n => hash.update(&chunk[..n]),
            }
        }
        drop(file);
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != want {
            return None;
        }
        #[cfg(unix)]
        std::fs::set_permissions(&new, std::os::unix::fs::PermissionsExt::from_mode(0o700)).ok()?;
        // (the version last: without it the program is not used)
        let _ = std::fs::remove_file(to.join("version"));
        std::fs::rename(&new, to.join(super::PROGRAM)).ok()?;
        std::fs::write(to.join("version"), tag).ok()
    })();
    let _ = std::fs::remove_file(&new);
    kept
}

/// `file`'s SHA-256 in a list of "<hash>  <name>" lines.
fn sum_of(sums: &str, file: &str) -> Option<String> {
    let mut lines = sums
        .lines()
        .filter_map(|l| l.split_once(char::is_whitespace));
    let (sum, _) = lines.find(|(_, name)| name.trim_start_matches([' ', '*']) == file)?;
    (sum.len() == 64).then(|| sum.to_ascii_lowercase())
}
