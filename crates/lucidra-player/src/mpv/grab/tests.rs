// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of the grab internals that need a real libmpv (skipped visibly without it, a failure
//! under `LUCIDRA_REQUIRE_MPV=1`).
use super::session::Session;

/// `frame_path` keeps ONE folder per process (`MADE`, the helper's single scratch), so the tests that
/// make frame folders take turns: parallel, one's folder replaced the other's record.
static ONE_FOLDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn session() -> Option<Session> {
    match Session::new() {
        Ok(s) => Some(s),
        Err(e) => {
            if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_some_and(|v| v == "1") {
                panic!("LUCIDRA_REQUIRE_MPV=1 but libmpv did not start: {e}");
            }
            eprintln!("SKIP grab unit test (no libmpv here): {e}");
            None
        }
    }
}

/// A grab decodes in software whatever Settings > Hardware decoding says (lead decision after the
/// review: a one-frame grab is faster without a GPU decoder's start).
#[test]
fn review_a_grab_handle_always_decodes_in_software() {
    let Some(s) = session() else { return };
    assert_eq!(s.string(c"hwdec").as_deref(), Some("no"));
}

/// Frame files have unguessable names in a folder only this process can use, and end in `.jpg`
/// (mpv takes the format from it).
#[test]
fn review_frame_files_are_unpredictable_in_a_private_folder() {
    let _one = ONE_FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let scratch = std::env::temp_dir().join(format!("lucidra-vt-names-{}", std::process::id()));
    let a = super::frame_path(&scratch).unwrap();
    let b = super::frame_path(&scratch).unwrap();
    assert_ne!(a, b);
    assert!(a.to_string_lossy().ends_with(".tmp.jpg"), "{a:?}");
    let dir = a.parent().unwrap();
    assert_eq!(dir, b.parent().unwrap(), "one folder per process");
    let name = dir.file_name().unwrap().to_string_lossy();
    assert!(
        name.starts_with(&format!("p{}-", std::process::id())),
        "{name}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Only work running past its limit counts as stuck, and it stops counting when it ends.
#[test]
fn review_only_work_past_its_limit_is_stuck() {
    use super::hang;
    use std::time::Duration;
    let t = hang::begin();
    assert_eq!(
        hang::stuck_after(Duration::from_secs(60)),
        0,
        "young work is not stuck"
    );
    assert!(hang::stuck_after(Duration::ZERO) >= 1);
    drop(t);
    assert_eq!(hang::stuck_after(Duration::ZERO), hang::count());
}

/// A helper that exits by itself takes its (empty) frame folder with it.
#[test]
fn review_an_exiting_helper_removes_its_frame_folder() {
    let _one = ONE_FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let scratch = std::env::temp_dir().join(format!("lucidra-vt-exit-{}", std::process::id()));
    let file = super::frame_path(&scratch).unwrap();
    let dir = file.parent().unwrap().to_path_buf();
    assert!(dir.is_dir());
    super::remove_scratch_folder();
    assert!(!dir.exists(), "the folder is left behind");
    let _ = std::fs::remove_dir_all(&scratch);
}
