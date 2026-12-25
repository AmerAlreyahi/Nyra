// SPDX-License-Identifier: GPL-3.0-or-later
//! Owner 2026-12-23: "make it fully changed, even using different app will see it changed".
use super::*;
use lucidra_media::image as media;
use media::testing::{jpeg_of, quarters};

const W: u32 = 48;
const H: u32 = 32;

/// A real JPEG in a folder of its own.
fn photo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nyra-turn-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.jpg");
    std::fs::write(&file, jpeg_of(&quarters(W, H), W, H)).unwrap();
    file
}

/// What any app shows of the file: its size and its top-left colour.
fn on_disk(path: &std::path::Path) -> (u32, u32, [u8; 3]) {
    let ticket = media::Ticket::new();
    let mut seen = None;
    media::open_with(path, (4000, 4000), true, &ticket, |step| {
        if let Ok(media::Step::Screen(px) | media::Step::Full(px)) = step {
            let p = media::testing::mean(&px.pixels, px.width, (1, 1, 6, 6));
            seen = Some((px.width, px.height, p));
        }
    });
    seen.expect("the file decodes")
}

fn shown(path: &std::path::Path) -> Viewer {
    let mut v = Viewer {
        viewport: Size::new(800.0, 600.0),
        ..Viewer::default()
    };
    v.show_decoded(
        vec![path.to_path_buf()],
        0,
        Header {
            format: media::Format::Jpeg,
            width: W,
            height: H,
            orientation: media::orient::Orientation::UPRIGHT,
            file_bytes: 1,
        },
        (W, H, quarters(W, H)),
        None,
    );
    v
}

fn send(v: &mut Viewer, msg: Msg) -> Effects {
    let mut s = settings::Viewer::default();
    v.update(msg, &mut s, false).1
}

/// The job as its thread runs it, and its answer.
fn run(v: &mut Viewer, quarters: u8) -> Effects {
    let path = v.saves.running.clone().expect("a write runs");
    let result = write(&path, quarters);
    send(v, Msg::Files(Act::Turned(path, quarters, result)))
}

/// R turns the file: another program sees it turned, the view stays as it was, the library is
/// told, and quick presses are one more write, not one each.
#[test]
fn owner_2026_12_23_a_turn_is_written_to_the_file() {
    let _one = crate::viewer::tests::serial();
    let path = photo("write");
    let (w, h, corner) = on_disk(&path);
    let mut v = shown(&path);
    send(&mut v, Msg::Rotate(true));
    assert!(
        v.saving(&path) && !v.can_trash(),
        "a Del waits for the write"
    );
    // two more while it is written
    send(&mut v, Msg::Rotate(true));
    send(&mut v, Msg::Rotate(true));
    let fx = run(&mut v, 1);
    assert_eq!(fx.changed, [Change::Edited(path.clone())]);
    let (w1, h1, corner1) = on_disk(&path);
    assert_eq!((w1, h1), (h, w));
    assert!(corner1 != corner, "the corner is another colour");
    assert_eq!(v.turn().quarters, 3, "the view does not jump");
    run(&mut v, 2);
    assert!(v.saves.running.is_none() && v.saves.waiting.is_empty() && v.can_trash());
    // a decode of the file now gives the photo as it was first decoded
    let turn = v.turn();
    assert_eq!((turn.quarters, turn.saved), (3, 3));
    // there and back: the file is as it was at the start
    send(&mut v, Msg::Rotate(true));
    run(&mut v, 1);
    assert_eq!(on_disk(&path), (w, h, corner));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Opened again, the photo is upright by its file alone: not turned twice.
#[test]
fn owner_2026_12_23_a_turned_photo_opened_again_is_not_turned_twice() {
    let _one = crate::viewer::tests::serial();
    for (flip, late) in [(false, false), (true, false), (false, true)] {
        let path = photo(&format!("again-{flip}-{late}"));
        let mut v = shown(&path);
        v.turns.entry(path.clone()).or_default().flip = flip;
        let by = if flip { 3 } else { 1 };
        send(&mut v, Msg::Rotate(true));
        // (the Viewer may close before the write is done)
        if late {
            let _ = v.close();
        }
        run(&mut v, by);
        let _ = v.close();
        let t = v.turns[&path];
        assert_eq!((t.quarters, t.saved, t.flip), (0, 0, flip), "{flip} {late}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}

/// A file that cannot be turned says so; the view stays turned, the file as it was, and nothing
/// is tried again by itself.
#[test]
fn owner_2026_12_23_a_turn_that_cannot_be_saved_says_so() {
    let _one = crate::viewer::tests::serial();
    let path = photo("refused");
    std::fs::write(&path, b"GIF89a not a jpeg").unwrap();
    let mut v = shown(&path);
    send(&mut v, Msg::Rotate(true));
    send(&mut v, Msg::Rotate(true));
    let fx = run(&mut v, 1);
    assert!(fx.changed.is_empty() && v.saves.running.is_none());
    assert_eq!(v.turn().quarters, 2);
    assert!(matches!(v.edits.line(), Some(Line::Failed(Op::Turn, _))));
    assert_eq!(std::fs::read(&path).unwrap(), b"GIF89a not a jpeg");
    // a photo that did not open is never turned blindly
    v.images.get_mut(&path).unwrap().error = Some(Error::Missing);
    send(&mut v, Msg::Rotate(true));
    assert!(v.saves.running.is_none());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// The decodes after a write take its quarters back off: pixels and size as first decoded.
#[test]
fn owner_2026_12_23_a_decode_after_the_write_matches_the_view() {
    let _one = crate::viewer::tests::serial();
    let path = photo("decode");
    let mut v = shown(&path);
    send(&mut v, Msg::Rotate(true));
    run(&mut v, 1);
    v.images.remove(&path); // (left the memory; asked again)
    // (a pool of this test's own: the app's channel is shared with every test beside it)
    let (to, mut rx) = mpsc::unbounded();
    (v.to_app, v.pool) = (Some(to), Some(Pool::new(1)));
    let _ = v.want();
    let end = Instant::now() + Duration::from_secs(20);
    let mut level = None;
    while level.is_none() && Instant::now() < end {
        match rx.try_recv() {
            Ok(crate::viewer::Done::Header(_, _, h)) => assert_eq!((h.width, h.height), (W, H)),
            Ok(crate::viewer::Done::Level { level: l, .. }) if l.stage >= Stage::Screen => {
                level = Some(l)
            }
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let l = level.expect("decoded");
    assert_eq!((l.width, l.height), (W, H));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
