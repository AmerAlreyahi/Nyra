// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn mark(at: f64, name: &str) -> Mark {
    let name = name.to_owned();
    Mark { at, name }
}

/// A folder of the test's own, gone with it.
struct Dir(std::path::PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("nyra-marks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// AC-BM-1: a moment goes in its place; one that is there already is not made twice.
#[test]
fn ac_bm_1_a_moment_goes_in_its_place() {
    let mut marks = Vec::new();
    assert_eq!(add(&mut marks, 60.0), Some((0, true)));
    assert_eq!(add(&mut marks, 10.0), Some((0, true)));
    assert_eq!(add(&mut marks, 30.0), Some((1, true)));
    assert_eq!(add(&mut marks, 30.3), Some((1, false)));
    assert_eq!(add(&mut marks, f64::NAN.max(-4.0)), Some((0, true)));
    assert_eq!(
        marks.iter().map(|m| m.at).collect::<Vec<_>>(),
        [0.0, 10.0, 30.0, 60.0]
    );
    let mut full: Vec<Mark> = (0..MAX_MARKS).map(|i| mark(i as f64 * 2.0, "")).collect();
    assert_eq!(add(&mut full, 9999.0), None);
}

/// AC-BM-2: written and read back, in a file of its own; a broken one is put aside and not lost.
#[test]
fn ac_bm_2_kept_in_a_file_of_its_own() {
    let dir = Dir::new("kept");
    let file = dir.0.join("bookmarks.toml");
    assert_eq!(Bookmarks::load(&file), Bookmarks::default());
    let mut all = Bookmarks::default();
    all.set(
        "/f/a.mkv",
        9,
        vec![
            mark(60.0, " الميناء \n"),
            mark(1.5, ""),
            mark(f64::NAN, "x"),
        ],
    );
    all.save(&file).unwrap();
    let back = Bookmarks::load(&file);
    assert_eq!(
        back.of("/f/a.mkv", 9),
        [mark(1.5, ""), mark(60.0, "الميناء")]
    );
    assert!(back.of("/f/b.mkv", 9).is_empty());

    std::fs::write(&file, "film = 3").unwrap();
    assert_eq!(Bookmarks::load(&file), Bookmarks::default());
    let aside = dir.0.join("bookmarks.toml.corrupt");
    assert_eq!(std::fs::read_to_string(aside).unwrap(), "film = 3");
}

/// AC-BM-3: a film that was moved keeps its moments; a copy beside it, or another film of that name, gets none.
#[test]
fn ac_bm_3_a_moved_film_is_known_again() {
    let dir = Dir::new("moved");
    let (old, new) = (dir.0.join("a.mkv"), dir.0.join("sub/a.mkv"));
    let (old, new) = (old.to_str().unwrap(), new.to_str().unwrap());
    std::fs::write(old, "film").unwrap();
    let mut all = Bookmarks::default();
    all.set(old, 4, vec![mark(5.0, "here")]);
    assert!(all.of(new, 4).is_empty(), "the first is still there");
    std::fs::remove_file(old).unwrap();
    assert_eq!(all.of(new, 4).len(), 1);
    assert!(all.of(new, 5).is_empty(), "another size, another film");
    all.set(new, 4, vec![mark(6.0, "")]);
    assert!(all.of(old, 5).is_empty());
    assert_eq!(all.of(new, 4), [mark(6.0, "")]);
    all.set(new, 4, Vec::new());
    assert_eq!(all, Bookmarks::default());
}

/// A name is one line and not endless.
#[test]
fn a_name_is_one_short_line() {
    assert_eq!(named("  a\nb\t "), "a b");
    assert_eq!(named(&"x".repeat(900)).chars().count(), MAX_NAME);
}
