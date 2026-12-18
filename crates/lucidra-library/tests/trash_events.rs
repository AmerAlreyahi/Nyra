// SPDX-License-Identifier: GPL-3.0-or-later
//! Nyra's Trash through the running library (docs/specs/trash.md AC-TRASH-1, AC-TRASH-8): the
//! record is written on the writer thread, the summary follows every write, and the list is
//! answered by the reader thread. 10,000 rows: the list's time is printed (release numbers in
//! `docs/perf.md`) and held to 30 ms (debug: ten times that).
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use lucidra_library::trash::{New, Row, Summary};
use lucidra_library::{Cmd, Event, Library, Options};

struct H {
    lib: Library,
    rx: Receiver<Event>,
}

fn start(name: &str) -> H {
    let dir = std::env::temp_dir().join(format!("nyra-trash-ev-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (tx, rx) = mpsc::channel();
    let lib = Library::start(
        dir,
        Options {
            scan_on_start: false,
            ..Options::default()
        },
        move |e| {
            let _ = tx.send(e);
        },
    );
    H { lib, rx }
}

impl H {
    fn until<T>(&self, mut f: impl FnMut(Event) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(e) => {
                    if let Some(t) = f(e) {
                        return t;
                    }
                }
                Err(_) => panic!("timed out"),
            }
        }
    }
}

fn rows(n: usize) -> Vec<New> {
    (0..n)
        .map(|i| New {
            path: PathBuf::from(format!("/pics/IMG_{i:06}.jpg")),
            asset: None,
            size: 1_000,
            at_ms: 1_000_000 + i as i64,
            handle: Some(format!("/t/Trash/info/{i}.trashinfo").into_bytes()),
        })
        .collect()
}

fn list(h: &H, generation: u64) -> (Duration, std::sync::Arc<[Row]>) {
    let t = Instant::now();
    h.lib.send(Cmd::ListTrash(generation));
    let got = h.until(|e| match e {
        Event::TrashRows(g, r) if g == generation => Some(r),
        _ => None,
    });
    (t.elapsed(), got)
}

/// AC-TRASH-1: one batch is recorded, the summary follows, a restore forgets the rows, and the
/// reader answers the list for the generation asked.
#[test]
fn ac_trash_1_the_record_is_written_summarised_and_listed() {
    let h = start("one");
    h.lib.send(Cmd::Trash(rows(3)));
    let s = h.until(|e| match e {
        Event::Trash(s) if s.count == 3 => Some(s),
        _ => None,
    });
    assert_eq!(
        s,
        Summary {
            count: 3,
            bytes: 3_000
        }
    );
    let (_, got) = list(&h, 7);
    assert_eq!(got.len(), 3);
    assert_eq!(got[0].key.1, 1_000_002, "newest first");
    h.lib.send(Cmd::Untrash(vec![got[0].key.clone()]));
    h.until(|e| matches!(e, Event::Trash(s) if s.count == 2).then_some(()));
}

/// AC-TRASH-8: 10,000 rows listed by the reader.
#[test]
fn ac_trash_8_ten_thousand_rows_list_in_time() {
    let h = start("tenk");
    h.lib.send(Cmd::Trash(rows(10_000)));
    h.until(|e| matches!(e, Event::Trash(s) if s.count == 10_000).then_some(()));
    let (took, got) = list(&h, 1);
    let (again, _) = list(&h, 2);
    assert_eq!(got.len(), 10_000);
    eprintln!(
        "PERF trash list 10k: first {} ms, again {} ms",
        took.as_millis(),
        again.as_millis()
    );
    let ceiling = if cfg!(debug_assertions) { 300 } else { 30 };
    assert!(again.as_millis() <= ceiling, "{} ms", again.as_millis());
}
