// SPDX-License-Identifier: GPL-3.0-or-later
//! `Cmd::Hold` through the whole library (spec `saver-mode.md` AC-SAVER-5): a scan started while
//! held waits and reports itself paused; lifting the hold finishes it; Cancel does not wait for
//! the hold.
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lucidra_library::gate::SAVER;
use lucidra_library::{Cmd, Event, Library, Options};
use lucidra_media::image::testing::solid_jpeg;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-hold-lib-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn media(dir: &Path, n: usize) {
    for i in 0..n {
        let mut bytes = solid_jpeg(8, 6, [10, 20, 30]);
        bytes.extend_from_slice(&(i as u32).to_le_bytes());
        std::fs::write(dir.join(format!("IMG_{i:04}.jpg")), bytes).unwrap();
    }
}

struct Seen {
    rx: mpsc::Receiver<Event>,
    items: usize,
    paused: bool,
    idle: bool,
}

impl Seen {
    fn until(&mut self, what: &str, ok: impl Fn(&Seen) -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !ok(self) {
            match self
                .rx
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Ok(Event::Catalog(c)) => self.items = c.items.len(),
                Ok(Event::Progress(p)) => {
                    self.idle = false;
                    self.paused = p.paused;
                }
                Ok(Event::Idle) => self.idle = true,
                Ok(_) => {}
                Err(_) => panic!("timed out waiting for {what}"),
            }
        }
    }
}

fn start(data: &Path, hold: u8) -> (Library, Seen) {
    let (tx, rx) = mpsc::channel();
    let lib = Library::start(
        data.to_path_buf(),
        Options {
            scan_on_start: false,
            hold,
            ..Options::default()
        },
        move |e| {
            let _ = tx.send(e);
        },
    );
    (
        lib,
        Seen {
            rx,
            items: 0,
            paused: false,
            idle: false,
        },
    )
}

/// AC-SAVER-5: a new folder added while Saver holds starts, waits, says "paused"; `Hold(0)`
/// (Saver off, or Run now anyway) lets it finish and the progress is not paused any more.
#[test]
fn ac_saver_5_a_folder_added_while_held_is_paused_and_resumes() {
    let base = temp("resume");
    let pics = base.join("pics");
    std::fs::create_dir_all(&pics).unwrap();
    media(&pics, 40);
    let (lib, mut seen) = start(&base.join("data"), SAVER);
    lib.send(Cmd::AddRoot(pics));
    seen.until("a paused progress", |s| s.paused);
    assert_eq!(seen.items, 0, "nothing indexed while held");
    lib.send(Cmd::Hold(0));
    seen.until("all 40 items", |s| s.idle && s.items == 40);
    assert!(!seen.paused, "the last progress is not paused");
    drop(lib);
    let _ = std::fs::remove_dir_all(&base);
}

/// AC-SAVER-5: Cancel ends a held scan at once (the hold is not waited out).
#[test]
fn ac_saver_5_cancel_does_not_wait_for_the_hold() {
    let base = temp("cancel");
    let pics = base.join("pics");
    std::fs::create_dir_all(&pics).unwrap();
    media(&pics, 20);
    let (lib, mut seen) = start(&base.join("data"), SAVER);
    lib.send(Cmd::AddRoot(pics));
    seen.until("a paused progress", |s| s.paused);
    lib.send(Cmd::Cancel);
    seen.until("idle after cancel", |s| s.idle);
    drop(lib);
    let _ = std::fs::remove_dir_all(&base);
}
