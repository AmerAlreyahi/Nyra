// SPDX-License-Identifier: GPL-3.0-or-later
//! What the tests of the file operations share (rename, trash, the Viewer's Del): a scratch
//! folder that goes with the test, and the probe for a usable OS trash.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Makes every scratch folder unique within the process (tests run in parallel; a reused tag
/// once made two tests delete each other's folder).
static N: AtomicU32 = AtomicU32::new(0);

/// A fresh folder on the home's own disk (an OS trash needs a drive it can use; the temp dir may
/// be a RAM disk with none) that is removed when the test ends. Only ever our own scratch folder.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        let base = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .filter(|h| h.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!(
            ".lucidra-test-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    /// A file `name` holding `body`.
    pub fn file(&self, name: &str, body: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::write(&p, body).unwrap();
        p
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // a read-only folder (a test made one) must be writable to go
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The folder `d` is on tells `x` from `X` (two entries). Probed, not assumed from the OS: APFS and
/// NTFS default to no, a Linux mount may be either. A test whose setup needs two names that differ
/// only in case skips (`SKIPPED` on stderr) when this is false.
pub fn case_sensitive(d: &Scratch) -> bool {
    let probe = Scratch::new("case-probe");
    let _ = (d, probe.file("x", ""), probe.file("X", ""));
    let yes = fs::read_dir(&probe.0).is_ok_and(|r| r.count() == 2);
    if !yes {
        eprintln!("SKIPPED: this disk does not tell x from X apart");
    }
    yes
}

/// The disk accepts a file name that is not valid UTF-8 (APFS refuses with EILSEQ). Same skip.
#[cfg(unix)]
pub fn byte_names(d: &Scratch) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let yes = fs::write(d.0.join(std::ffi::OsStr::from_bytes(b"probe\xe9")), "").is_ok();
    if !yes {
        eprintln!("SKIPPED: this disk refuses file names that are not UTF-8");
    }
    yes
}

/// The OS has a trash these tests can use (probed by trashing a file in `d`); else the test is to
/// be skipped (`SKIPPED` on stderr), or fails when `LUCIDRA_REQUIRE_TRASH=1` (the CI jobs set it).
#[allow(clippy::disallowed_methods)]
pub fn has_trash(d: &Scratch) -> bool {
    let probe = d.file("probe.txt", "probe");
    let ok = crate::trash::trash(&probe).is_ok();
    if ok {
        forget(&probe);
    } else if std::env::var_os("LUCIDRA_REQUIRE_TRASH").is_some_and(|v| v == "1") {
        panic!("LUCIDRA_REQUIRE_TRASH=1 but this OS has no usable trash");
    } else {
        eprintln!("SKIPPED: no usable OS trash here (set LUCIDRA_REQUIRE_TRASH=1 to require it)");
    }
    ok
}

/// Takes what a test trashed out of the OS trash for good, so a run leaves the user's trash as it
/// found it (the trash crate's own purge; macOS has none: the item stays, tiny).
pub fn forget(path: &Path) {
    #[cfg(any(windows, all(unix, not(target_os = "macos"))))]
    {
        use ::trash::os_limited::{list, purge_all};
        let mine: Vec<_> = list()
            .unwrap_or_default()
            .into_iter()
            .filter(|i| i.original_path() == path)
            .collect();
        let _ = purge_all(mine);
    }
    #[cfg(target_os = "macos")]
    let _ = path;
}
