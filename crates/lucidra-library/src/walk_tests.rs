// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::collections::BTreeSet;

fn tree(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-walk-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    for f in [
        "a.jpg",
        "notes.txt",
        "2026/Wadi Rum/IMG_1.JPG",
        "2026/Wadi Rum/clip.mp4",
        "music/song.flac",
        ".hidden/x.jpg",
        "node_modules/pkg/logo.png",
        "Lib.photoslibrary/y.jpg",
        "صور/رحلة.png",
    ] {
        let p = d.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
    }
    d
}

fn found(root: &Path, skip_hidden: bool, threads: usize) -> BTreeSet<String> {
    let out = Mutex::new(BTreeSet::new());
    walk(
        root,
        threads,
        skip_hidden,
        &AtomicBool::new(false),
        &Counts::default(),
        || (),
        |_, f| {
            out.lock()
                .unwrap()
                .insert(f.rel.to_string_lossy().replace('\\', "/"));
        },
        |_| {},
    );
    out.into_inner().unwrap()
}

#[test]
fn ac_lib_3_walks_media_skips_hidden_and_system_folders() {
    let d = tree("skip");
    let want: BTreeSet<String> = [
        "a.jpg",
        "2026/Wadi Rum/IMG_1.JPG",
        "2026/Wadi Rum/clip.mp4",
        "music/song.flac",
        "صور/رحلة.png",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    for threads in [1, 4] {
        assert_eq!(found(&d, true, threads), want);
    }
    // the switch off: everything with a media extension
    assert_eq!(found(&d, false, 3).len(), 8);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn ac_lib_7_a_cancelled_walk_stops() {
    let d = tree("cancel");
    let cancel = AtomicBool::new(true);
    let n = Mutex::new(0);
    walk(
        &d,
        2,
        true,
        &cancel,
        &Counts::default(),
        || (),
        |_, _| *n.lock().unwrap() += 1,
        |_| {},
    );
    assert_eq!(*n.lock().unwrap(), 0);
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn review_a_dot_folder_whose_name_is_not_utf8_is_skipped() {
    use std::os::unix::ffi::OsStrExt;
    assert!(skip_folder(OsStr::from_bytes(b".\xff hidden"), false, true));
    assert!(!skip_folder(OsStr::from_bytes(b"\xff shown"), false, true));
}

#[test]
fn review_empty_files_are_not_media() {
    let d = tree("empty");
    fs::write(d.join("empty.jpg"), b"").unwrap();
    fs::write(d.join("empty.mp4"), b"").unwrap();
    let got = found(&d, true, 2);
    assert!(
        !got.contains("empty.jpg") && !got.contains("empty.mp4"),
        "{got:?}"
    );
    assert!(got.contains("a.jpg"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn review_a_panic_while_visiting_skips_the_file_and_the_walk_ends() {
    let d = tree("panic");
    let (tx, rx) = std::sync::mpsc::channel();
    let root = d.clone();
    std::thread::spawn(move || {
        let n = Mutex::new(0);
        walk(
            &root,
            3,
            true,
            &AtomicBool::new(false),
            &Counts::default(),
            || (),
            |_, f| {
                if f.rel.ends_with("a.jpg") {
                    panic!("a decoder's bug");
                }
                *n.lock().unwrap_or_else(|e| e.into_inner()) += 1;
            },
            |_| {},
        );
        let _ = tx.send(n.into_inner().unwrap_or_else(|e| e.into_inner()));
    });
    let n = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the walk hung after a panic");
    assert_eq!(n, 4, "the other files were visited");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn ac_lib_8_a_missing_root_is_an_unreadable_folder_not_a_panic() {
    let counts = Counts::default();
    walk(
        Path::new("/no/such/lucidra/root"),
        2,
        true,
        &AtomicBool::new(false),
        &counts,
        || (),
        |_, _| {},
        |_| {},
    );
    assert_eq!(counts.unreadable.load(Ordering::Relaxed), 1);
}
