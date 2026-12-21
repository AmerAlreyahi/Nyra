// SPDX-License-Identifier: GPL-3.0-or-later
//! ACT guards (docs/specs/activity-and-storage.md "Guards"; AGENTS.md "Fix once, guard forever"):
//! source scans that keep the one-anchor, one-model, one-notify, no-I/O-in-view, no-polling and
//! LTR-numbers rules true for every later change. Each allowlist names what exists today for a
//! reason; a new file is not on it.
use std::path::{Path, PathBuf};

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Every non-test `.rs` file under `dir` (relative to `src`), with its text.
fn files(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs")
                && !p
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .ends_with("_tests.rs")
            {
                let rel = p
                    .strip_prefix(src())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, std::fs::read_to_string(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn app() -> Vec<(String, String)> {
    files(&src())
}

/// The files of `all` that contain `needle` and are not in `allowed` (a path prefix each).
fn offenders<'a>(all: &'a [(String, String)], needles: &[&str], allowed: &[&str]) -> Vec<&'a str> {
    all.iter()
        .filter(|(p, t)| {
            needles.iter().any(|n| t.contains(n)) && !allowed.iter().any(|a| p.starts_with(a))
        })
        .map(|(p, _)| p.as_str())
        .collect()
}

/// What places things by a computed point and is not a card: the music filter's dropdown panel
/// (a menu, which keeps its own placement) and the grid's tiles and day headers.
const PLACES: [&str; 2] = ["view/music/filters.rs", "view/library/tiles.rs"];

/// Guard 1: no card is placed by hand. `pin(..).position(..)` (a computed point) is only the
/// kit's `popover.rs`; the app's other users are in [`PLACES`]; the cards are hung by `popover::snapped`.
#[test]
fn ac_act_guard_one_anchor() {
    let all = app();
    // (a free `pin(` — not a method `.pin(` — whose statement continues into `.position(point)`;
    // an iterator's `.position(|x| ..)` is not a placement)
    let places_by_hand = |t: &str| {
        t.match_indices("pin(").any(|(i, _)| {
            let free = !t[..i].ends_with(|c: char| c == '.' || c.is_alphanumeric() || c == '_');
            let statement = t[i..].split(';').next().unwrap_or("");
            free && statement
                .match_indices(".position(")
                .any(|(j, _)| !statement[j + 10..].starts_with('|'))
        })
    };
    let hand: Vec<&str> = all
        .iter()
        .filter(|(p, t)| places_by_hand(t) && !PLACES.contains(&p.as_str()))
        .map(|(p, _)| p.as_str())
        .collect();
    assert!(
        hand.is_empty(),
        "a card placed by hand, not by popover::snapped: {hand:?}"
    );
    let host = &all
        .iter()
        .find(|(p, _)| p == "view/activity/mod.rs")
        .unwrap()
        .1;
    assert!(
        host.contains("popover::snapped"),
        "the cards are hung by popover::snapped"
    );
    let kit = std::fs::read_to_string(src().join("../../lucidra-kit/src/popover.rs")).unwrap();
    assert!(kit.contains("pub fn snap(") && kit.contains("pub fn snapped<"));
}

/// Guard 2: the status surfaces read the model, nothing else. The scan's own state and the
/// updater are read only in `activity/` (and its shell glue); what else touches them is the
/// library's own state or the one title-bar glide, listed here with its reason.
#[test]
fn ac_act_guard_one_model() {
    let all = app();
    let allowed = [
        "activity/",
        "view/activity/",
        "app/status.rs",
        "app/updating.rs",
        // the updater's own driver: it reads `lucidra_update` and writes the model (AC-ACT-4)
        "updates.rs",
        "updates/",
        // the library's own state (it keeps `progress` for its Settings rows)
        "library.rs",
        "library/",
        // Settings › Library: each folder's own progress line ("42 % · 1,200 of 3,000"), not status
        "view/settings/library_page.rs",
        // the pill's glide is a field of the shell (boot, its beat, its owner)
        "app.rs",
        "app/boot.rs",
        "app/subscription.rs",
    ];
    let bad = offenders(
        &all,
        &["library.progress", ".index_share", "lucidra_update"],
        &allowed,
    );
    assert!(bad.is_empty(), "read the activity model instead: {bad:?}");
    // (the model's indexing run is read through `activity.` only inside those places, and
    // through `State::indexing_now` elsewhere)
    let bad = offenders(&all, &["activity.indexing"], &allowed);
    assert!(
        bad.is_empty(),
        "use State::indexing_now or the model's views: {bad:?}"
    );
}

/// Guard 3: every notice goes through `notify`; the toast pills are drawn in a few places only.
/// The three below are the toasts that existed before the Activity model (the context menus'
/// Copied and failure line, the Viewer's file toast, the floating player's); each is a
/// follow-up to route through `State::notify` (the undo stack of SEL stays its own surface).
#[test]
fn ac_act_guard_one_notify() {
    let all = app();
    // (and the Undo stack's toasts and the Trash page's note: their own surfaces, SEL and TRASH;
    // People's undo banner (merged / hidden / removed, with Undo) is an undo toast of its own)
    let allowed = [
        "view/people.rs",
        "view/context.rs",
        "view/viewer.rs",
        "view/current.rs",
        "undo/view.rs",
        "trash/view.rs",
    ];
    let bad = offenders(
        &all,
        &[
            "toast::toast(",
            "toast::with_action(",
            "toast::with_actions(",
        ],
        &allowed,
    );
    assert!(bad.is_empty(), "raise it through State::notify: {bad:?}");
    let mut seen: Vec<&str> = Vec::new();
    for (p, t) in &all {
        if t.contains("activity.notices.notify(") && !p.starts_with("app/status.rs") {
            seen.push(p);
        }
    }
    assert!(
        seen.is_empty(),
        "notices.notify is State::notify's: {seen:?}"
    );
}

/// Guard 4: no disk, SQLite or OS space call in a view or in the model; they are read in
/// `storage/probe.rs` on a thread.
#[test]
fn ac_act_guard_no_io_in_view() {
    let all = app();
    let scanned: Vec<_> = all
        .iter()
        .filter(|(p, _)| {
            (p.starts_with("view/") || p.starts_with("activity/") || p.starts_with("storage/"))
                && p != "storage/probe.rs"
        })
        .cloned()
        .collect();
    let bad = offenders(
        &scanned,
        &[
            "std::fs::",
            "statvfs",
            "GetDiskFreeSpaceExW",
            "rusqlite",
            "disk::space",
            "disk::volume",
        ],
        &[],
    );
    assert!(
        bad.is_empty(),
        "disk reads live in storage/probe.rs: {bad:?}"
    );
}

/// Guard 5: no timer and no sleep in the model or the Storage code; the beat is the shell's,
/// asked for only while a toast or a finished run is up (`Activity::needs_beat`).
#[test]
fn ac_act_guard_no_polling() {
    let all = app();
    let scanned: Vec<_> = all
        .iter()
        .filter(|(p, _)| p.starts_with("activity/") || p.starts_with("storage/"))
        .cloned()
        .collect();
    let bad = offenders(&scanned, &["time::every", "thread::sleep"], &[]);
    assert!(bad.is_empty(), "no polling: {bad:?}");
    let sub = &all
        .iter()
        .find(|(p, _)| p == "app/subscription.rs")
        .unwrap()
        .1;
    assert!(
        sub.contains("self.activity.needs_beat()"),
        "the beat is asked for only by needs_beat"
    );
}

/// Guard 6: in the Activity and Storage views every value is filled in through the helpers that
/// keep figures left to right (`words::fmt`) or carry their own reading order (`fmt_raw`); a bare
/// `i18n::fmt(` would let a number or a `%` flip in Arabic.
#[test]
fn ac_act_guard_ltr_numbers() {
    let all = app();
    let scanned: Vec<_> = all
        .iter()
        .filter(|(p, _)| {
            (p.starts_with("view/activity/") || p.starts_with("view/storage/"))
                && p != "view/activity/words.rs"
        })
        .cloned()
        .collect();
    let bad = offenders(&scanned, &["i18n::fmt("], &[]);
    assert!(bad.is_empty(), "use words::fmt or words::fmt_raw: {bad:?}");
}

/// AC-ACT-7b: no tile, disc or outline behind the new icons and none round the cards, banner,
/// toast or pill: nothing in these views draws a border with a width.
#[test]
fn ac_act_7b_no_outline_on_the_new_surfaces() {
    let all = app();
    let scanned: Vec<_> = all
        .iter()
        .filter(|(p, _)| p.starts_with("view/activity/") || p.starts_with("view/storage/"))
        .cloned()
        .collect();
    let bad = offenders(
        &scanned,
        &[".width(1.0)", ".width(2.0)", "Border::default().width("],
        &[],
    );
    assert!(bad.is_empty(), "no outline: {bad:?}");
}
