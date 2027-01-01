// SPDX-License-Identifier: GPL-3.0-or-later
//! A Blu-ray's titles, from its playlists (`BDMV/PLAYLIST/*.mpls`), and its name, where it carries one.
use super::*;

/// The Blu-ray in `files`; `label` is what its disc is called.
pub(super) fn read(files: &mut dyn Files, label: &str, root: &Path) -> Option<Disc> {
    let mut names = files.list("BDMV/PLAYLIST");
    names.retain(|n| n.ends_with(".MPLS"));
    names.sort();
    let (mut titles, mut seen) = (Vec::new(), Vec::new());
    // (a disc made to confuse has hundreds that play the same pieces, in any order)
    for name in names.iter().take(2000) {
        let Some(list) = files.read(&format!("BDMV/PLAYLIST/{name}")) else {
            continue;
        };
        let (Some((pieces, secs)), Ok(number)) = (playlist(&list), name[..name.len() - 5].parse())
        else {
            continue;
        };
        // a list that plays one piece over and over is a menu's or a trap's, and one played before is that one
        let looped = (pieces.iter()).any(|p| pieces.iter().filter(|q| *q == p).count() > 2);
        if looped || seen.contains(&pieces) {
            continue;
        }
        seen.push(pieces);
        titles.push(Title { number, secs });
    }
    let called = own_name(files).unwrap_or_else(|| words(label));
    Some(Disc {
        kind: Kind::BluRay,
        name: called,
        titles: worth(titles),
        locked: !files.list("AACS").is_empty(),
        root: root.to_path_buf(),
    })
}

/// The pieces a playlist plays (the file, from and to), and how long they are together.
type Piece = ([u8; 5], usize, usize);
fn playlist(b: &[u8]) -> Option<(Vec<Piece>, f64)> {
    if !b.starts_with(b"MPLS") {
        return None;
    }
    let at = be32(b, 8)?;
    let count = be16(b, at.checked_add(6)?)?;
    let mut row = at + 10;
    let mut pieces = Vec::new();
    for _ in 0..count {
        let file: [u8; 5] = b.get(row + 2..row + 7)?.try_into().ok()?;
        let (from, to) = (be32(b, row + 14)?, be32(b, row + 18)?);
        pieces.push((file, from, to));
        row += 2 + be16(b, row)?;
    }
    // (a clock of 45,000 a second)
    let secs = (pieces.iter()).map(|(_, from, to)| to.saturating_sub(*from) as f64 / 45_000.0);
    let secs = secs.sum();
    Some((pieces, secs))
}

/// The name in the disc's own description (`BDMV/META/DL/bdmt_eng.xml`, or the first there is).
fn own_name(files: &mut dyn Files) -> Option<String> {
    let mut names = files.list("BDMV/META/DL");
    names.retain(|n| n.starts_with("BDMT_") && n.ends_with(".XML"));
    names.sort_by_key(|n| (n != "BDMT_ENG.XML", n.clone()));
    let text = files.read(&format!("BDMV/META/DL/{}", names.first()?))?;
    let text = String::from_utf8_lossy(&text);
    let after = &text[text.find("<di:name>")? + 9..];
    let name = &after[..after.find("</di:name>")?];
    // (the five signs XML cannot hold as they are)
    let name = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(name.trim().to_string(), |n, (from, to)| n.replace(from, to));
    let name = name.replace(" - Blu-ray™", "").replace(" - Blu-ray", "");
    (!name.is_empty() && name.chars().count() <= 200 && !name.contains('<')).then_some(name)
}
