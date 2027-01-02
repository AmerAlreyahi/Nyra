// SPDX-License-Identifier: GPL-3.0-or-later
//! The Timeline, the Videos page and the folders in the order the user chose
//! (docs/specs/sorting.md): by date, name, length, size, dimensions, quality, type or folder,
//! each either way, with headings that follow it.
//!
//! One walk gives every item a number, and the numbers are sorted. Items with the same one stay
//! newest first, and those the library knows nothing of (no dimensions, no length) come last,
//! both ways round.
use std::sync::Arc;

use lucidra_core::sorting::{Sort, SortKey};
use lucidra_library::catalog::{Catalog, Initial, ranks_of};
use lucidra_library::{Item, Kind};

use crate::grid::Section;
use crate::library::Ordered;
use crate::view::library::civil;

/// What a heading says when the days do not (`view::library::head_words` words it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    /// Names that begin with this letter; with a figure; with anything else.
    Letter(char),
    Figure,
    Sign,
    /// The bands of [`SIZES`], [`PIXELS`] and [`LENGTHS`], the highest first.
    Size(usize),
    Pixels(usize),
    Length(usize),
    Grade(Grade),
    /// A video's lines: one of [`LINES`], 0 for fewer.
    Lines(u32),
    /// `JPEG`, `MP4`.
    Type(Arc<str>),
    /// An index into the catalog's folders.
    Folder(u32),
    /// The library does not know.
    Unknown,
}

/// A heading's least bytes, pixels and milliseconds, the highest first; the last band is what
/// is under them all.
pub const SIZES: [u64; 4] = [1 << 30, 100 << 20, 16 << 20, 1 << 20];
pub const PIXELS: [u64; 3] = [24_000_000, 8_000_000, 2_000_000];
pub const LENGTHS: [u64; 4] = [3_600_000, 1_200_000, 300_000, 60_000];
/// The lines videos are made in (and the least that pass for them, a cropped film's included).
pub const LINES: [(u32, u64); 5] = [
    (4320, 4000),
    (2160, 2000),
    (1440, 1400),
    (1080, 1000),
    (720, 700),
];

/// How good a photo or a video looks, in four steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    Low,
    Medium,
    High,
    VeryHigh,
}

/// The bytes a pixel takes in a picture that lost nothing one can see; `None`: the format loses
/// nothing. A picture with fewer bytes than that shows less than its pixels promise.
fn full_bytes(ext: &str) -> Option<f64> {
    match ext {
        "jpg" | "jpeg" | "jpe" | "jfif" | "mpo" => Some(0.2),
        "webp" | "heic" | "heif" | "avif" | "jxl" => Some(0.1),
        _ => None,
    }
}

/// The lines of a video `w` × `h`, as they are called: 1920 × 800 is 1080p, and so is a phone's
/// 1080 × 1920. 0: fewer than 720.
fn lines(w: u32, h: u32) -> u32 {
    let (long, short) = (u64::from(w.max(h)), u64::from(w.min(h)));
    let tall = short.max(long * 9 / 16);
    LINES
        .iter()
        .find(|(_, least)| tall >= *least)
        .map_or(0, |l| l.0)
}

/// An item's quality as one number that sorts, and its step. A photo's: the pixels it really
/// holds, `measured` in the picture itself ([`Catalog::held`]); while that is not known (0), its
/// dimensions, less what the compression took by the size of its file. A video's: its lines, then
/// its bytes per second.
fn quality(it: &Item, measured: u32) -> Option<(u64, Grade)> {
    if it.width == 0 || it.height == 0 {
        return None;
    }
    let (grade, pixels, rate) = if it.kind == Kind::Video {
        let lines = lines(it.width, it.height);
        let grade = match lines {
            2160.. => Grade::VeryHigh,
            1080.. => Grade::High,
            720.. => Grade::Medium,
            _ => Grade::Low,
        };
        let rate = it.size / u64::from(it.duration_ms).max(1);
        (grade, u64::from(lines) * u64::from(lines) * 16 / 9, rate)
    } else {
        let held = if measured > 0 {
            u64::from(measured)
        } else {
            let pixels = u64::from(it.width) * u64::from(it.height);
            let kept = full_bytes(&ext_of(it)).map_or(1.0, |full| {
                (it.size as f64 / (pixels as f64 * full)).clamp(0.0, 1.0)
            });
            (pixels as f64 * kept) as u64
        };
        let grade = match held {
            12_000_000.. => Grade::VeryHigh,
            5_000_000.. => Grade::High,
            2_000_000.. => Grade::Medium,
            _ => Grade::Low,
        };
        (grade, held, 0)
    };
    let key = (grade as u64) << 60 | pixels.min((1 << 32) - 1) << 28 | rate.min((1 << 28) - 1);
    Some((key, grade))
}

/// The pixels item `i` was measured to hold; 0: not measured.
fn measured(cat: &Catalog, i: u32) -> u32 {
    cat.held.get(i as usize).copied().unwrap_or(0)
}

/// The name's ending in lower case (empty: none).
fn ext_of(it: &Item) -> String {
    let ext = std::path::Path::new(&*it.name).extension();
    ext.map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// The type as its heading says it: one word for a format's several endings.
fn type_of(it: &Item) -> String {
    let ext = ext_of(it);
    match ext.as_str() {
        "jpg" | "jpe" | "jfif" => "JPEG".into(),
        "tif" => "TIFF".into(),
        "heif" => "HEIC".into(),
        "mpg" => "MPEG".into(),
        _ => ext.to_uppercase(),
    }
}

fn band(bands: &[u64], n: u64) -> usize {
    bands.iter().position(|b| n >= *b).unwrap_or(bands.len())
}

fn letter(it: &Item) -> Head {
    match Initial::of(&it.name.to_string_lossy()) {
        Initial::Sign => Head::Sign,
        Initial::Figure => Head::Figure,
        Initial::Letter(c) => Head::Letter(c),
    }
}

/// `items` (newest first) sorted by `sort`; `None` keeps the order it has.
fn arrange(cat: &Catalog, items: &[u32], sort: Sort) -> Option<Vec<u32>> {
    let item = |i: u32| &cat.items[i as usize];
    // a date's number, moved so that it stays in order without a sign
    let date = |d: i64| Some((d as u64) ^ (1 << 63));
    let known = |n: u64| (n > 0).then_some(n);
    let types: Vec<u32>;
    let dirs: Vec<u64>;
    let key: Box<dyn Fn(usize, u32) -> Option<u64> + '_> = match sort.key {
        SortKey::Taken if sort.desc => return None,
        SortKey::Taken => Box::new(move |_, i| date(item(i).date)),
        SortKey::Modified => Box::new(move |_, i| date(item(i).modified)),
        SortKey::Name => {
            let ranks = cat.name_ranks();
            Box::new(move |_, i| Some(u64::from(ranks[i as usize])))
        }
        SortKey::Length => Box::new(move |_, i| known(u64::from(item(i).duration_ms))),
        SortKey::Size => Box::new(move |_, i| Some(item(i).size)),
        SortKey::Dimensions => {
            Box::new(move |_, i| known(u64::from(item(i).width) * u64::from(item(i).height)))
        }
        SortKey::Quality => Box::new(move |_, i| quality(item(i), measured(cat, i)).map(|q| q.0)),
        SortKey::Type => {
            let mut words: Vec<String> = items.iter().map(|&i| type_of(item(i))).collect();
            let all = words.clone();
            words.sort_unstable();
            words.dedup();
            let at = |w: &String| words.binary_search(w).map_or(0, |n| n as u32);
            types = match words.first().is_some_and(String::is_empty) {
                // (no ending: 0, not known)
                true => all.iter().map(at).collect(),
                false => all.iter().map(|w| at(w) + 1).collect(),
            };
            Box::new(|n, _| known(u64::from(types[n])))
        }
        SortKey::Folder => {
            let ranks = ranks_of(cat.dirs.iter().map(|d| &*d.name));
            // (two folders of one name are two headings: by their own number)
            dirs = ranks
                .iter()
                .zip(0u64..)
                .map(|(r, n)| u64::from(*r) << 32 | n)
                .collect();
            Box::new(|_, i| Some(dirs[item(i).dir as usize]))
        }
    };
    let mut keyed: Vec<(bool, u64, u32)> = items
        .iter()
        .enumerate()
        .map(|(n, &i)| match key(n, i) {
            Some(k) => (false, if sort.desc { !k } else { k }, n as u32),
            None => (true, 0, n as u32),
        })
        .collect();
    keyed.sort_unstable();
    Some(keyed.iter().map(|k| items[k.2 as usize]).collect())
}

/// A folder's items as the folders are sorted (`None`: as they are).
pub fn folder(cat: &Catalog, dir: u32, sort: Sort) -> Option<Vec<u32>> {
    arrange(cat, &cat.dirs.get(dir as usize)?.items, sort)
}

impl Ordered {
    /// `self` (newest first, by day) sorted by `sort`, with the headings of it. `videos`: on the
    /// Videos page, whose quality headings are the lines.
    pub fn sorted(self, cat: &Catalog, sort: Sort, videos: bool) -> Ordered {
        let Some(order) = arrange(cat, &self.order, sort) else {
            return self;
        };
        if sort.key == SortKey::Taken {
            return Ordered::sectioned(cat, order);
        }
        if sort.key == SortKey::Modified {
            return Ordered::by_days(order.into_iter().map(|i| {
                let it = &cat.items[i as usize];
                (i, it.modified)
            }));
        }
        let mut kind: Option<(String, Arc<str>)> = None;
        let mut head = |i: u32, it: &Item| match sort.key {
            SortKey::Name => letter(it),
            SortKey::Length if it.duration_ms == 0 => Head::Unknown,
            SortKey::Length => Head::Length(band(&LENGTHS, u64::from(it.duration_ms))),
            SortKey::Size => Head::Size(band(&SIZES, it.size)),
            SortKey::Dimensions => match u64::from(it.width) * u64::from(it.height) {
                0 => Head::Unknown,
                n => Head::Pixels(band(&PIXELS, n)),
            },
            SortKey::Quality => match quality(it, measured(cat, i)) {
                None => Head::Unknown,
                Some(_) if videos => Head::Lines(lines(it.width, it.height)),
                Some((_, grade)) => Head::Grade(grade),
            },
            SortKey::Type => {
                let word = type_of(it);
                match &kind {
                    _ if word.is_empty() => Head::Unknown,
                    Some((was, shared)) if *was == word => Head::Type(shared.clone()),
                    _ => {
                        let shared: Arc<str> = word.as_str().into();
                        kind = Some((word, shared.clone()));
                        Head::Type(shared)
                    }
                }
            }
            SortKey::Folder => Head::Folder(it.dir),
            SortKey::Taken | SortKey::Modified => Head::Unknown,
        };
        let mut out = Ordered::default();
        for i in order {
            let h = head(i, &cat.items[i as usize]);
            if out.heads.last() != Some(&h) {
                out.heads.push(h);
                out.sections.push(Section {
                    start: out.order.len() as u32,
                    len: 0,
                });
            }
            if let Some(s) = out.sections.last_mut() {
                s.len += 1;
            }
            out.order.push(i);
        }
        // (no days: whatever reads one reads the first)
        out.days = vec![0; out.sections.len()];
        out
    }

    /// Items with their times (seconds), in the order they come, sectioned by day.
    pub fn by_days(items: impl IntoIterator<Item = (u32, i64)>) -> Ordered {
        let mut o = Ordered::default();
        for (i, seconds) in items {
            let day = seconds.div_euclid(86_400);
            if o.days.last() != Some(&day) {
                let year = civil(day).0;
                if o.years.last().is_none_or(|y| y.0 != year) {
                    o.years.push((year, o.days.len() as u32));
                }
                o.days.push(day);
                o.sections.push(Section {
                    start: o.order.len() as u32,
                    len: 0,
                });
            }
            if let Some(s) = o.sections.last_mut() {
                s.len += 1;
            }
            o.order.push(i);
        }
        o
    }
}

#[cfg(test)]
#[path = "sort_tests.rs"]
mod tests;
