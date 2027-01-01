// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SO-11 through the whole library: pictures are measured once somebody sorts by Quality, the
//! answers come with the catalog, and they are still there the next time.
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use lucidra_media::image::testing::{jpeg_at, leaves, resized};

use super::*;
use crate::{Cmd, Event, Library, Options, db};

const SIZE: (u32, u32) = (1024, 640);

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-quality-lib-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("data")).unwrap();
    std::fs::create_dir_all(d.join("media")).unwrap();
    d
}

/// A sharp picture, the same scene enlarged four times, and a file that is no picture inside.
fn media(dir: &Path) {
    let (w, h) = SIZE;
    let sharp = leaves(w, h, 5);
    std::fs::write(dir.join("sharp.jpg"), jpeg_at(&sharp, w, h, 90)).unwrap();
    let small = leaves(w / 4, h / 4, 5);
    let large = jpeg_at(&resized(&small, (w / 4, h / 4), SIZE), w, h, 90);
    std::fs::write(dir.join("enlarged.jpg"), &large).unwrap();
    // (its header says 1024 x 640; the rest is cut off)
    std::fs::write(dir.join("cut.jpg"), &large[..700]).unwrap();
}

fn start(data: &Path, measure: bool) -> (Library, Receiver<Event>) {
    let (tx, rx) = channel();
    let options = Options {
        scan_on_start: false,
        measure,
        ..Options::default()
    };
    let lib = Library::start(data.to_path_buf(), options, move |e| {
        let _ = tx.send(e);
    });
    (lib, rx)
}

/// The next catalog that is `ok`.
fn until(rx: &Receiver<Event>, what: &str, ok: impl Fn(&Catalog) -> bool) -> Arc<Catalog> {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(Event::Catalog(c)) if ok(&c) => return c,
            Ok(_) => {}
            Err(_) => panic!("timed out waiting for {what}"),
        }
    }
}

fn held(cat: &Catalog, name: &str) -> u32 {
    let at = cat.items.iter().position(|i| *i.name == *name).unwrap();
    cat.held.get(at).copied().unwrap_or(0)
}

#[test]
fn ac_so_11_measured_when_asked_and_kept_for_the_next_time() {
    let dir = temp("kept");
    let (data, pictures) = (dir.join("data"), dir.join("media"));
    media(&pictures);
    let whole = SIZE.0 * SIZE.1;

    let (lib, rx) = start(&data, false);
    lib.send(Cmd::AddRoot(pictures));
    let cat = until(&rx, "the scan", |c| c.items.len() >= 2);
    assert!(cat.held.is_empty(), "nobody asked");
    assert!(!data.join(FILE).exists(), "nobody asked");

    lib.send(Cmd::Measure);
    let both = |c: &Catalog| held(c, "sharp.jpg") > 0 && held(c, "enlarged.jpg") > 0;
    let cat = until(&rx, "the answers", both);
    let (sharp, enlarged) = (held(&cat, "sharp.jpg"), held(&cat, "enlarged.jpg"));
    assert!(sharp > whole * 4 / 5, "{sharp} of {whole}");
    assert!(enlarged < whole / 8, "{enlarged} of {whole}");
    drop(lib);
    // (the channel closes when the last of the library's threads is gone)
    while rx.recv_timeout(Duration::from_secs(60)).is_ok() {}

    // the next start has them in its first catalog, and the catalog itself never changed
    let (lib, rx) = start(&data, true);
    let cat = until(&rx, "a catalog", |_| true);
    assert_eq!(
        (held(&cat, "sharp.jpg"), held(&cat, "enlarged.jpg")),
        (sharp, enlarged)
    );
    let version: u32 = db::open_reader(&data)
        .and_then(|c| c.query_row("PRAGMA user_version", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(version as usize, db::MIGRATIONS.len());
    drop(lib);
    while rx.recv_timeout(Duration::from_secs(60)).is_ok() {}

    // without the file, a page that opens sorted by Quality has them measured again: no scan
    // and no command comes first
    // (the measuring thread closes the file a moment after the events end, and Windows deletes no
    // open file)
    let end = Instant::now() + Duration::from_secs(60);
    while let Err(e) = std::fs::remove_file(data.join(FILE)) {
        assert!(Instant::now() < end, "{e}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let (lib, rx) = start(&data, true);
    let cat = until(&rx, "the answers again", both);
    assert_eq!(held(&cat, "sharp.jpg"), sharp);
    drop(lib);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_so_11_a_damaged_or_another_measures_file_is_made_again() {
    let dir = temp("damaged");
    std::fs::write(
        dir.join(FILE),
        b"not a database, and long enough to be read as one".repeat(99),
    )
    .unwrap();
    let (conn, known) = open(&dir).unwrap();
    assert!(known.is_empty());
    conn.execute(
        "INSERT INTO quality VALUES (?1, 0.5)",
        [[7u8; 32].as_slice()],
    )
    .unwrap();
    drop(conn);
    let (conn, known) = open(&dir).unwrap();
    assert_eq!(known.get(&[7; 32]), Some(&0.5));
    conn.pragma_update(None, "user_version", quality::VERSION + 1)
        .unwrap();
    drop(conn);
    assert!(open(&dir).unwrap().1.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
