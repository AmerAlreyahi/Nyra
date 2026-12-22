// SPDX-License-Identifier: GPL-3.0-or-later
//! The rule categories' edges and the page's counts (AC-CAT-1..3).
use std::path::{Path, PathBuf};

use super::*;
use crate::categories::by_id;
use crate::db::{Facts, Row, Writer, open, open_reader};
use crate::kind::Kind;
use crate::search::run;

struct Fix {
    dir: PathBuf,
    w: Writer,
    root: i64,
    n: u8,
}

impl Fix {
    fn new(name: &str) -> Fix {
        let dir = std::env::temp_dir().join(format!("lucidra-cat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut w, _) = open(&dir, crate::db::BUSY).unwrap();
        let root = w.add_root(Path::new("/pics")).unwrap().unwrap().id;
        Fix { dir, w, root, n: 0 }
    }

    /// Adds one item and returns its first id byte.
    fn put(&mut self, kind: Kind, (w, h): (u32, u32), screenshot: bool) -> u8 {
        self.n += 1;
        let n = self.n;
        let facts = Facts {
            id: [n; 32],
            kind,
            ext: "jpg".into(),
            size: 1000,
            width: Some(w),
            height: Some(h),
            orientation: None,
            duration_ms: None,
            // (later items are newer)
            taken_at: Some(1_700_000_000 + i64::from(n)),
            taken_sub_ms: None,
            modified_at: 1_000_000,
            camera: None,
            lens: None,
            is_screenshot: screenshot,
            is_selfie: false,
            title: None,
            artist: None,
            album: None,
            track_no: None,
            disc_no: None,
            year: None,
            genre: None,
            audio_codec: None,
        };
        let row = Row::Put {
            root: self.root,
            rel: format!("{n}.jpg").into(),
            mtime: 1_000_000,
            facts: Box::new(facts),
            key: None,
        };
        self.w.apply(&[row]).unwrap();
        n
    }

    fn sql(&self, sql: &str) {
        self.w.conn().execute_batch(sql).unwrap();
    }

    /// The ids (first byte) category `id` finds, sorted.
    fn found(&self, id: &str) -> Vec<u8> {
        let q = Query {
            expr: Some(by_id(id).unwrap().expr()),
        };
        let mut v: Vec<u8> = run::ids(&open_reader(&self.dir).unwrap(), &q, None)
            .unwrap()
            .iter()
            .map(|i| i[0])
            .collect();
        v.sort_unstable();
        v
    }

    fn tiles(&self) -> Vec<Tile> {
        load(&open_reader(&self.dir).unwrap()).unwrap()
    }
}

impl Drop for Fix {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn ac_cat_1_resolution_bands_are_exclusive_by_the_long_side() {
    let mut f = Fix::new("res");
    f.put(Kind::Image, (1919, 1000), false);
    let b = f.put(Kind::Image, (1920, 1000), false);
    let c = f.put(Kind::Video, (1000, 2559), false);
    let d = f.put(Kind::Image, (2560, 1000), false);
    let e = f.put(Kind::Image, (3839, 100), false);
    let g = f.put(Kind::Video, (3840, 2160), false);
    let h = f.put(Kind::Image, (100, 7679), false);
    let i = f.put(Kind::Image, (7680, 4320), false);
    assert_eq!(f.found("res_fhd"), [b, c]);
    assert_eq!(f.found("res_2k"), [d, e]);
    assert_eq!(f.found("res_4k"), [g, h]);
    assert_eq!(f.found("res_8k"), [i]);
}

#[test]
fn ac_cat_1_orientation_and_shape_edges() {
    let mut f = Fix::new("shape");
    let tall = f.put(Kind::Image, (1000, 2000), false);
    let wide = f.put(Kind::Image, (2000, 1000), false);
    let square = f.put(Kind::Image, (970, 1000), false);
    let square_wide = f.put(Kind::Image, (1030, 1000), false);
    let not_square = f.put(Kind::Image, (1040, 1000), false);
    f.put(Kind::Video, (1000, 2000), false);
    let w22 = f.put(Kind::Image, (2200, 1000), false);
    let w33 = f.put(Kind::Image, (3399, 1000), false);
    let w34 = f.put(Kind::Image, (3400, 1000), false);
    assert_eq!(f.found("vertical"), [tall, square]);
    assert_eq!(
        f.found("horizontal"),
        [wide, square_wide, not_square, w22, w33, w34]
    );
    assert_eq!(f.found("square"), [square, square_wide]);
    assert_eq!(f.found("ultrawide"), [w22, w33]);
    assert_eq!(f.found("panorama"), [w34]);
}

#[test]
fn ac_cat_1_wallpaper_edges() {
    let mut f = Fix::new("wall");
    let desk_min = f.put(Kind::Image, (1920, 1238), false); // 1.551
    let desk_max = f.put(Kind::Image, (2400, 1000), false);
    f.put(Kind::Image, (1919, 1080), false); // too narrow
    f.put(Kind::Image, (1920, 1280), false); // 1.5
    f.put(Kind::Image, (2410, 1000), false); // too wide
    f.put(Kind::Image, (1920, 1080), true); // a screenshot
    f.put(Kind::Video, (1920, 1080), false); // a film
    let phone = f.put(Kind::Image, (1080, 1920), false); // 0.5625
    let phone_thin = f.put(Kind::Image, (1080, 2571), false); // 0.4201
    f.put(Kind::Image, (1079, 1920), false); // too narrow
    f.put(Kind::Image, (1100, 1919), false); // too short
    f.put(Kind::Image, (1300, 2000), false); // 0.65
    f.put(Kind::Image, (1080, 2600), false); // 0.415
    f.put(Kind::Image, (1080, 1920), true); // a screenshot
    assert_eq!(f.found("wallpaper_desktop"), [desk_min, desk_max]);
    assert_eq!(f.found("wallpaper_phone"), [phone, phone_thin]);
}

#[test]
fn ac_cat_2_counts_and_newest_cover_of_live_items_only_empty_hidden() {
    let mut f = Fix::new("counts");
    assert!(f.tiles().is_empty(), "nothing in an empty library");
    let old = f.put(Kind::Image, (1000, 1000), false);
    let new = f.put(Kind::Image, (1000, 1000), false);
    let gone = f.put(Kind::Image, (1000, 1000), false);
    let hex = |n: u8| crate::ident::hex(&[n; 32]);
    f.sql(&format!(
        "UPDATE assets SET missing_since = 1 WHERE id = '{}'",
        hex(gone)
    ));
    // a cat twice over (model and user: one item), a rejected dog, a cat on a gone item
    f.sql(&format!(
        "INSERT INTO tags(asset_id, tag, source, model) VALUES
            ('{o}', 'cat', 1, 'm'), ('{o}', 'cat', 2, NULL), ('{n}', 'dog', 1, 'm'),
            ('{g}', 'cat', 1, 'm');
         UPDATE tags SET rejected = 1 WHERE tag = 'dog';",
        o = hex(old),
        n = hex(new),
        g = hex(gone)
    ));
    let tiles = f.tiles();
    let ids: Vec<_> = tiles.iter().map(|t| (t.id, t.count, t.cover[0])).collect();
    assert_eq!(ids, [("square", 2, new), ("cat", 1, old)]);
}

#[test]
fn ac_cat_2_every_tile_counts_what_its_page_shows() {
    let mut f = Fix::new("agree");
    for (i, wh) in [
        (1920, 1080),
        (1080, 1920),
        (4000, 4000),
        (7680, 2160),
        (3440, 1440),
        (2560, 1440),
    ]
    .into_iter()
    .enumerate()
    {
        f.put(Kind::Image, wh, i == 0);
    }
    f.sql(
        "INSERT INTO tags(asset_id, tag, source, model) \
         SELECT id, 'screenshot', 1, 'm' FROM assets LIMIT 2",
    );
    let tiles = f.tiles();
    for c in ALL {
        let shown = f.found(c.id).len();
        let tile = tiles.iter().find(|t| t.id == c.id).map_or(0, |t| t.count);
        assert_eq!(tile as usize, shown, "{}", c.id);
    }
}

#[test]
fn ac_cat_3_every_category_has_english_arabic_and_a_query() {
    for c in ALL {
        assert!(!c.en.is_empty() && !c.ar.is_empty(), "{} unnamed", c.id);
        let q = Query {
            expr: Some(c.expr()),
        };
        assert!(sql::compile(&q, &[]).is_some(), "{} has no query", c.id);
        for name in [c.en, c.ar] {
            let found = crate::categories::from_search(&format!("tag:\"{name}\""));
            assert_eq!(found.map(|x| x.id), Some(c.id), "{name}");
        }
    }
    assert!(ALL.iter().filter(|c| c.source != Source::Model).count() < 63);
}

/// AC-CAT-2: a tile knows whether it holds a video (its count then says "items").
#[test]
fn ac_cat_2_a_tile_says_whether_it_holds_a_video() {
    let mut f = Fix::new("videos");
    let still = f.put(Kind::Image, (4000, 3000), false);
    let film = f.put(Kind::Video, (3840, 2160), false);
    let hex = |n: u8| crate::ident::hex(&[n; 32]);
    f.sql(&format!(
        "INSERT INTO tags(asset_id, tag, source, model) VALUES
            ('{s}', 'cat', 1, 'm'), ('{s}', 'sky', 1, 'm'), ('{v}', 'sky', 1, 'm');",
        s = hex(still),
        v = hex(film)
    ));
    let videos: Vec<_> = f.tiles().iter().map(|t| (t.id, t.videos)).collect();
    assert_eq!(
        videos,
        [
            ("res_4k", true),
            ("horizontal", false),
            ("cat", false),
            ("sky", true)
        ]
    );
}
