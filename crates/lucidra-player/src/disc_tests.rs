// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[path = "../tests/support/discs.rs"]
mod made;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let at = std::env::temp_dir().join(format!("lucidra-disc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        Dir(at)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn lengths(d: &Disc) -> Vec<(u32, u32)> {
    d.titles.iter().map(|t| (t.number, t.secs as u32)).collect()
}

/// AC-DI-1: a DVD's folder, its inner folder and its `.IFO` are the same disc, with its titles.
#[test]
fn ac_di_1_a_dvd_as_a_folder() {
    let dir = Dir::new("dvd");
    let root = dir.0.join("COAST_ROAD");
    made::write(&root.join("VIDEO_TS"), &made::dvd(&[&[6482, 760], &[130]]));
    let disc = look(&root).expect("a DVD");
    assert_eq!(disc.kind, Kind::Dvd);
    assert_eq!(disc.name, "Coast Road");
    assert_eq!(lengths(&disc), [(1, 6482), (2, 760), (3, 130)]);
    assert_eq!(disc.film(), Some(0));
    assert_eq!(disc.root, root);
    for inner in ["VIDEO_TS", "VIDEO_TS/VIDEO_TS.IFO"] {
        assert_eq!(look(&root.join(inner)), Some(disc.clone()), "{inner}");
    }
    assert_eq!(disc.address(Pick::Film), "dvd://0");
    assert_eq!(disc.address(Pick::Title(3)), "dvd://2");
    assert_eq!(disc.place(Pick::Title(3)), Some(2));
}

/// AC-DI-4: a DVD whose film is scrambled says so, as a folder and as an image; one whose film is not does not.
#[test]
fn ac_di_4_a_protected_dvd() {
    let dir = Dir::new("css");
    for (scrambling, locked) in [(0x10u8, true), (0x00, false)] {
        let mut film = Vec::new();
        for _ in 0..500 {
            let mut pack = vec![0u8; 2048];
            pack[..4].copy_from_slice(&[0, 0, 1, 0xBA]);
            pack[0x0E..0x12].copy_from_slice(&[0, 0, 1, 0xE0]);
            pack[0x14] = 0x81 | scrambling;
            film.extend(pack);
        }
        let mut files = made::dvd(&[&[6482]]);
        files.push(("VTS_01_1.VOB".into(), film));
        made::write(&dir.0.join("VIDEO_TS"), &files);
        assert_eq!(look(&dir.0).unwrap().locked, locked);
        let image = dir.0.join("film.iso");
        std::fs::write(&image, made::iso("FILM", "VIDEO_TS", &files)).unwrap();
        assert_eq!(look(&image).unwrap().locked, locked);
    }
}

/// A disc mounted with its names in small letters is one too.
#[test]
fn ac_di_1_small_letters() {
    let dir = Dir::new("small");
    let files: Vec<_> = (made::dvd(&[&[90]]).into_iter())
        .map(|(n, b)| (n.to_lowercase(), b))
        .collect();
    made::write(&dir.0.join("video_ts"), &files);
    let disc = look(&dir.0).expect("a DVD");
    assert_eq!(lengths(&disc), [(1, 90)]);
}

/// AC-DI-2: the image of a DVD, its name from its label.
#[test]
fn ac_di_2_the_image_of_a_dvd() {
    let dir = Dir::new("iso");
    let file = dir.0.join("film.iso");
    let files = made::dvd(&[&[20, 5400]]);
    std::fs::write(&file, made::iso("NIGHT_HARBOUR", "VIDEO_TS", &files)).unwrap();
    let disc = look(&file).expect("a DVD");
    assert_eq!((disc.kind, &*disc.name), (Kind::Dvd, "Night Harbour"));
    assert_eq!(lengths(&disc), [(1, 20), (2, 5400)]);
    assert_eq!((disc.film(), &disc.root), (Some(1), &file));
    // a label that says nothing: the file's own name
    let plain = dir.0.join("The Quiet Sea.ISO");
    std::fs::write(&plain, made::iso("DVD_VIDEO", "VIDEO_TS", &files)).unwrap();
    assert_eq!(look(&plain).unwrap().name, "The Quiet Sea");
    // an image of something else
    let other = dir.0.join("setup.iso");
    std::fs::write(&other, made::iso("SETUP", "BOOT", &files)).unwrap();
    assert_eq!(look(&other), None);
}

/// AC-DI-3: a Blu-ray's titles: one per list, without the copies and the lists that only loop.
#[test]
fn ac_di_3_a_blu_ray() {
    let dir = Dir::new("bd");
    let root = dir.0.join("DISC");
    let s = 45_000;
    made::write(
        &root.join("BDMV/PLAYLIST"),
        &[
            ("00000.mpls".into(), made::playlist(&[("00001", s, 31 * s)])),
            (
                "00801.mpls".into(),
                made::playlist(&[("00002", 0, 3600 * s), ("00003", 0, 60 * s)]),
            ),
            (
                "00802.mpls".into(),
                made::playlist(&[("00002", 0, 3600 * s), ("00003", 0, 60 * s)]),
            ),
            (
                "00900.mpls".into(),
                made::playlist(&[("00001", 0, 9000 * s); 4]),
            ),
            ("00901.mpls".into(), b"MPLS0200\xff\xff\xff\xff".to_vec()),
        ],
    );
    let disc = look(&root).expect("a Blu-ray");
    assert_eq!((disc.kind, disc.locked), (Kind::BluRay, false));
    // ("DISC" names nothing)
    assert_eq!(disc.name, "");
    assert_eq!(lengths(&disc), [(0, 30), (801, 3660)]);
    assert_eq!(disc.address(Pick::Film), "bd://mpls/801");
    assert_eq!(disc.address(Pick::Menu), "bd://menu");
    // its own name, and what a protected one holds
    std::fs::create_dir_all(root.join("BDMV/META/DL")).unwrap();
    std::fs::write(
        root.join("BDMV/META/DL/bdmt_eng.xml"),
        "<disclib><di:name>Night &amp; Harbour - Blu-ray™</di:name></disclib>",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("AACS")).unwrap();
    std::fs::write(root.join("AACS/Unit_Key_RO.inf"), [0; 16]).unwrap();
    let disc = look(&root.join("BDMV/PLAYLIST/../../BDMV")).expect("a Blu-ray");
    assert_eq!((&*disc.name, disc.locked), ("Night & Harbour", true));
}

/// A folder that is none, and files cut short or made to harm: no disc or no titles, never a panic.
#[test]
fn ac_di_4_what_is_no_disc_or_a_broken_one() {
    let dir = Dir::new("bad");
    assert_eq!(look(&dir.0), None);
    assert_eq!(look(&dir.0.join("missing.iso")), None);
    std::fs::write(dir.0.join("empty.iso"), []).unwrap();
    assert_eq!(look(&dir.0.join("empty.iso")), None);
    let files = made::dvd(&[&[60, 70]]);
    let whole = made::iso("X", "VIDEO_TS", &files);
    let list = made::playlist(&[("00001", 0, 9), ("00002", 0, 9)]);
    // (any byte of the small files made wrong, and every length of them)
    let mut seed = 7u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 8) as usize
    };
    let iso = dir.0.join("x.iso");
    for _ in 0..400 {
        let mut b = whole.clone();
        for _ in 0..3 {
            let at = next() % b.len();
            b[at] = next() as u8;
        }
        b.truncate(b.len() - next() % 9000);
        std::fs::write(&iso, &b).unwrap();
        let _ = look(&iso);
        let mut small = Loose(files.clone());
        for (_, b) in &mut small.0 {
            let at =
                ([0xC4, 0xC8, 0xCC, 2048, 2056, 4096, 4104][next() % 7] + next() % 8) % b.len();
            b[at] = next() as u8;
            b.truncate(b.len() - next() % 3000);
        }
        let _ = dvd::read(&mut small, "X", &dir.0);
        let mut b = list.clone();
        let at = next() % b.len();
        b[at] = next() as u8;
        b.truncate(b.len() - next() % 30);
        let _ = bluray::read(&mut Loose(vec![("00001.MPLS".into(), b)]), "X", &dir.0);
    }
}

/// Files in memory, by their last name.
struct Loose(Vec<(String, Vec<u8>)>);

impl Files for Loose {
    fn middle(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn list(&mut self, _: &str) -> Vec<String> {
        self.0.iter().map(|f| f.0.clone()).collect()
    }
    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        let f = self.0.iter().find(|f| name.ends_with(&f.0))?;
        Some(f.1.clone())
    }
}

#[test]
fn a_label_as_words() {
    for (label, name) in [
        ("COAST_ROAD", "Coast Road"),
        ("The Coast Road", "The Coast Road"),
        ("DVD_VIDEO", ""),
        ("  ", ""),
        ("ÉTÉ_89", "Été 89"),
        ("فيلم", "فيلم"),
    ] {
        assert_eq!(words(label), name, "{label}");
    }
}
