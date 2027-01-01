// SPDX-License-Identifier: GPL-3.0-or-later
//! A DVD's titles, from its `.IFO` files: `VIDEO_TS.IFO` lists them and says which set each is in, the set's own
//! file which programme chains it plays, and how long those are.
use super::*;
use std::collections::HashMap;

const SECTOR: usize = 2048;

/// The DVD in `files`; `label` is what its disc is called.
pub(super) fn read(files: &mut dyn Files, label: &str, root: &Path) -> Option<Disc> {
    let main = files.read("VIDEO_TS/VIDEO_TS.IFO")?;
    if !main.starts_with(b"DVDVIDEO-VMG") {
        return None;
    }
    let locked = (1..=99u8)
        .map(|set| format!("VIDEO_TS/VTS_{set:02}_1.VOB"))
        .map_while(|film| files.middle(&film))
        .any(|b| scrambled(&b));
    Some(Disc {
        kind: Kind::Dvd,
        name: words(label),
        titles: worth(titles(files, &main).unwrap_or_default()),
        locked,
        root: root.to_path_buf(),
    })
}

/// Some pack in `b` (whole sectors, one to each) has its content scrambled, which it says of itself.
fn scrambled(b: &[u8]) -> bool {
    b.as_chunks::<SECTOR>()
        .0
        .iter()
        .any(|p| p.starts_with(&[0, 0, 1, 0xBA]) && p[0x0D] & 7 == 0 && p[0x14] & 0x30 != 0)
}

fn titles(files: &mut dyn Files, main: &[u8]) -> Option<Vec<Title>> {
    let table = be32(main, 0xC4)?.checked_mul(SECTOR)?;
    let count = be16(main, table)?.min(99);
    let mut sets: HashMap<u8, Option<Vec<u8>>> = HashMap::new();
    let mut out = Vec::new();
    for i in 0..count {
        let row = main.get(table + 8 + i * 12..table + 20 + i * 12)?;
        let (set, title) = (row[6], usize::from(row[7]));
        let file = sets.entry(set).or_insert_with(|| {
            (files.read(&format!("VIDEO_TS/VTS_{set:02}_0.IFO")))
                .or_else(|| files.read(&format!("VIDEO_TS/VTS_{set:02}_0.BUP")))
                .filter(|b| b.starts_with(b"DVDVIDEO-VTS"))
        });
        let secs = file.as_deref().and_then(|f| length(f, title));
        out.push(Title {
            number: i as u32 + 1,
            secs: secs.unwrap_or(0.0),
        });
    }
    Some(out)
}

/// How long the set's `title` (from 1) is: each programme chain its chapters are in, once.
fn length(set: &[u8], title: usize) -> Option<f64> {
    let parts = be32(set, 0xC8)?.checked_mul(SECTOR)?;
    let chains = be32(set, 0xCC)?.checked_mul(SECTOR)?;
    let count = be16(set, parts)?;
    let at = title.checked_sub(1).filter(|t| *t < count)?;
    let start = be32(set, parts + 8 + at * 4)?;
    let end = match at + 1 < count {
        true => be32(set, parts + 12 + at * 4)?,
        false => be32(set, parts + 4)? + 1,
    };
    let mut seen = Vec::new();
    for part in (start..end).step_by(4).take(999) {
        let chain = be16(set, parts.checked_add(part)?)?;
        if chain > 0 && !seen.contains(&chain) {
            seen.push(chain);
        }
    }
    let secs = seen.iter().filter_map(|chain| {
        let row = chains.checked_add(8 + (chain - 1) * 8)?;
        let chain = chains.checked_add(be32(set, row + 4)?)?;
        time(set.get(chain + 4..chain + 8)?)
    });
    Some(secs.sum())
}

/// Hours, minutes, seconds and frames, each as two decimal digits; the frames' top two bits say how many make a
/// second.
fn time(b: &[u8]) -> Option<f64> {
    let two = |b: u8| {
        let (tens, ones) = (b >> 4, b & 15);
        (tens < 10 && ones < 10).then(|| f64::from(tens * 10 + ones))
    };
    let rate = if b[3] >> 6 == 1 { 25.0 } else { 30.0 };
    let frames = two(b[3] & 0x3F)?;
    Some(two(b[0])? * 3600.0 + two(b[1])? * 60.0 + two(b[2])? + frames / rate)
}
