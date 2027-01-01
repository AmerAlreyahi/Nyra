// SPDX-License-Identifier: GPL-3.0-or-later
use super::super::tests::{Fake, playing, send};
use super::*;
use lucidra_core::settings::Settings;
use std::sync::Arc;

fn film() -> (Video, Arc<Fake>, Settings) {
    let mut s = Settings::default();
    let (v, fake) = playing("a.mkv", 5400.0, &mut s);
    (v, fake, s)
}

fn at(v: &mut Video, secs: f64, s: &mut Settings) {
    send(v, Msg::Seek(secs as f32), s);
}

fn kept(v: &Video) -> Vec<(f64, &str)> {
    (v.marks.list.iter())
        .map(|m| (m.at, m.name.as_str()))
        .collect()
}

/// AC-BM-4: Shift+B keeps the moment and says so; the same moment again is not a second one.
#[test]
fn ac_bm_4_the_key_keeps_this_moment() {
    let (mut v, _, mut s) = film();
    at(&mut v, 600.0, &mut s);
    send(&mut v, Msg::Key(Key::Bookmark), &mut s);
    send(&mut v, Msg::Key(Key::Bookmark), &mut s);
    assert_eq!(kept(&v), [(600.0, "")]);
    assert_eq!(v.marks.note.as_ref().unwrap().0, Noted::Added(600.0));
    assert!(v.menu.is_none(), "the film is not covered");
    at(&mut v, 30.0, &mut s);
    send(&mut v, Msg::Key(Key::Bookmark), &mut s);
    assert_eq!(kept(&v), [(30.0, ""), (600.0, "")], "in the film's order");
    let later = Instant::now() + lucidra_kit::motion::TOAST_FOR;
    v.marks_beat(later);
    assert!(v.marks.note.is_none());
}

/// AC-BM-5: a name is typed in place; Enter keeps it, Esc puts the old one back, another control keeps it.
#[test]
fn ac_bm_5_a_name_is_typed_in_place() {
    let (mut v, fake, mut s) = film();
    at(&mut v, 600.0, &mut s);
    send(&mut v, Msg::Marks(Marks::Here), &mut s);
    send(&mut v, Msg::Marks(Marks::Name(600.0)), &mut s);
    assert_eq!(
        v.menu,
        Some(Menu::Marks),
        "the note's button opens the page"
    );
    assert!(!v.may_hide(), "the controls stay while a name is typed");
    send(
        &mut v,
        Msg::Marks(Marks::Typed(" The\nchase ".into())),
        &mut s,
    );
    send(&mut v, Msg::Marks(Marks::Keep), &mut s);
    assert_eq!(kept(&v), [(600.0, "The chase")]);

    send(&mut v, Msg::Marks(Marks::Name(600.0)), &mut s);
    send(&mut v, Msg::Marks(Marks::Typed("x".into())), &mut s);
    let _ = v.escape(&mut s);
    assert_eq!(kept(&v), [(600.0, "The chase")]);
    assert!(v.marks.naming.is_none() && v.menu == Some(Menu::Marks));

    send(&mut v, Msg::Marks(Marks::Name(600.0)), &mut s);
    send(&mut v, Msg::Marks(Marks::Typed("The end".into())), &mut s);
    fake.take();
    send(&mut v, Msg::PlayPause, &mut s);
    assert_eq!(kept(&v), [(600.0, "The end")]);
    assert_eq!(fake.take().len(), 1, "and the button did its own work");

    // (closing the page with the name half typed keeps it too)
    send(&mut v, Msg::Marks(Marks::Name(600.0)), &mut s);
    send(&mut v, Msg::Marks(Marks::Typed("Last".into())), &mut s);
    send(&mut v, Msg::StagePress, &mut s);
    assert_eq!(kept(&v), [(600.0, "Last")]);
}

/// AC-BM-5: a row goes to its moment; one removed by mistake comes back with its name.
#[test]
fn ac_bm_5_go_there_remove_and_undo() {
    let (mut v, fake, mut s) = film();
    v.test_marks(vec![
        Mark {
            at: 60.0,
            name: "one".into(),
        },
        Mark {
            at: 120.5,
            name: "two".into(),
        },
    ]);
    fake.take();
    send(&mut v, Msg::Marks(Marks::Go(120.5)), &mut s);
    assert_eq!(v.position, 120.5);
    assert!(fake.take().iter().any(|c| c.starts_with("seek 120.5")));
    send(&mut v, Msg::Marks(Marks::Remove(60.0)), &mut s);
    assert_eq!(kept(&v), [(120.5, "two")]);
    send(&mut v, Msg::Marks(Marks::Undo), &mut s);
    assert_eq!(kept(&v), [(60.0, "one"), (120.5, "two")]);
    assert!(v.marks.note.is_none());
    send(&mut v, Msg::Marks(Marks::Undo), &mut s);
    assert_eq!(v.marks.list.len(), 2, "undo is once");
}

/// AC-BM-6: the preview on a flag has its name.
#[test]
fn ac_bm_6_a_flag_has_its_name() {
    let (mut v, _, _) = film();
    v.test_marks(vec![Mark {
        at: 120.25,
        name: "two".into(),
    }]);
    assert_eq!(v.marks.flagged(120.25_f32).unwrap().name, "two");
    assert!(v.marks.flagged(121.0).is_none());
}

/// AC-BM-7: a link has none, and says why.
#[test]
fn ac_bm_7_a_link_has_none() {
    let (mut v, _, mut s) = film();
    v.path = Some("https://example.com/live.m3u8".into());
    assert!(!v.markable());
    send(&mut v, Msg::Key(Key::Bookmark), &mut s);
    assert!(v.marks.list.is_empty() && v.marks.note.is_none());
    assert!(v.said.is_some());
}

/// AC-BM-2: what the file holds of another film is not this one's; one kept before the file was read stays.
#[test]
fn ac_bm_2_the_files_list_arrives_late() {
    let (mut v, _, mut s) = film();
    let one = vec![Mark {
        at: 60.0,
        name: "one".into(),
    }];
    send(
        &mut v,
        Msg::Marks(Marks::Loaded("/films/b.mkv".into(), 4, one.clone())),
        &mut s,
    );
    assert!(v.marks.list.is_empty());
    at(&mut v, 600.0, &mut s);
    send(&mut v, Msg::Key(Key::Bookmark), &mut s);
    let name = key(v.path.as_ref().unwrap());
    send(&mut v, Msg::Marks(Marks::Loaded(name, 4, one)), &mut s);
    assert_eq!(kept(&v), [(60.0, "one"), (600.0, "")]);
}

/// AC-BM-2: written and read through the file, the newest write last whatever order they come in.
#[test]
fn ac_bm_2_writes_keep_their_order() {
    let dir = std::env::temp_dir().join(format!("nyra-marks-order-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("bookmarks.toml");
    let list = |n: usize| -> Vec<Mark> {
        (0..n)
            .map(|i| Mark {
                at: i as f64 * 10.0,
                name: String::new(),
            })
            .collect()
    };
    let film = "/order/a.mkv";
    let (old, new) = (
        NEXT.fetch_add(1, Ordering::Relaxed),
        NEXT.fetch_add(1, Ordering::Relaxed),
    );
    write(&file, film.into(), 0, list(3), new).unwrap();
    write(&file, film.into(), 0, list(1), old).unwrap();
    assert_eq!(read(&file, film.as_ref(), film).1.len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-BM-2: another film starts with none of this one's, and the place they are kept in stays.
#[test]
fn ac_bm_2_another_film_starts_empty() {
    let (mut v, _, mut s) = film();
    let file =
        std::env::temp_dir().join(format!("nyra-none-{}/bookmarks.toml", std::process::id()));
    v.marks.file = Some(file.clone());
    v.test_marks(vec![Mark {
        at: 60.0,
        name: String::new(),
    }]);
    let _ = v.open("/films/b.mkv".into(), &mut s);
    assert!(v.marks.list.is_empty());
    assert_eq!(v.marks.file, Some(file));
}
