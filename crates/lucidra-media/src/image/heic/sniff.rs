// SPDX-License-Identifier: GPL-3.0-or-later
//! HEIF by content (AC-HC-1) and the primary image's shown size from the container alone
//! (ISO 14496-12 boxes, ISO 23008-12 properties), so a header costs no OS decoder: the `ftyp`
//! brand, then `meta` → `pitm` + `iprp` (`ipco` properties, `ipma` associations) → the primary
//! item's `ispe` (stored size), `clap` (crop) and `irot` (turn). Every read is bounded.

/// The brands that make a file HEIF for the Viewer (`ftyp` major or compatible).
const BRANDS: [&[u8; 4]; 7] = [
    b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1",
];
/// The `ftyp` brands a file may list (the box is a few dozen bytes; this stops a hostile one).
const MAX_BRANDS: usize = 64;
/// The most boxes read from one level, and properties from `ipco` (a hostile count is bounded).
const MAX_BOXES: usize = 4096;

/// Is `bytes` a HEIF file by its `ftyp` box: a HEIC-family brand, major or compatible, and not
/// an AVIF (`avif`/`avis` are the AVIF decoder's: `image`'s, or none).
pub fn is_heif(bytes: &[u8]) -> bool {
    let Some(body) = boxes(bytes)
        .next()
        .filter(|b| &b.kind == b"ftyp")
        .map(|b| b.body)
    else {
        return false;
    };
    // (the major brand, then the compatible ones after the minor version)
    let brands: Vec<&[u8]> = body
        .get(..4)
        .into_iter()
        .chain(
            body.get(8..)
                .unwrap_or_default()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| &c[..]),
        )
        .take(MAX_BRANDS)
        .collect();
    if brands.iter().any(|b| *b == b"avif" || *b == b"avis") {
        return false;
    }
    brands.iter().any(|b| BRANDS.iter().any(|k| &k[..] == *b))
}

/// The longest side a thumbnail item may claim (iPhones write about 320 px; a header claiming
/// more is not a thumbnail).
pub const MAX_THUMB_SIDE: u32 = 1024;

/// What the container says of the primary image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    /// The shown size: `ispe` after the crop and the turn.
    pub width: u32,
    pub height: u32,
    /// The size of the `thmb` thumbnail item of the primary image, when it has one within
    /// [`MAX_THUMB_SIDE`]: the OS decoder is asked for it as the first frame (AC-HC-1).
    pub thumb: Option<(u32, u32)>,
    /// The `ispe` size, before any crop or turn (some decoders return the whole coded image).
    pub coded: (u32, u32),
    /// The size before the turn (what a decoder that ignores `irot` returns).
    pub unturned: (u32, u32),
    /// The `irot` turn as an EXIF orientation (1 none, 8 = 90° counter-clockwise, 3, 6).
    pub exif_orientation: u16,
}

struct Box<'a> {
    kind: [u8; 4],
    body: &'a [u8],
}

/// The boxes of one level of `bytes` (stops at the first malformed one).
fn boxes(bytes: &[u8]) -> impl Iterator<Item = Box<'_>> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let size = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let kind: [u8; 4] = rest.get(4..8)?.try_into().ok()?;
        let (head, total) = match size {
            0 => (8, rest.len()),
            1 => (
                16,
                u64::from_be_bytes(rest.get(8..16)?.try_into().ok()?) as usize,
            ),
            n => (8, n),
        };
        let body = rest.get(head..total)?;
        rest = &rest[total..];
        Some(Box { kind, body })
    })
    .take(MAX_BOXES)
}

fn child<'a>(body: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(body).find(|b| &b.kind == kind).map(|b| b.body)
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The item id of the `thmb` thumbnail of `primary`: the `iref` box has `thmb` references from
/// the thumbnail item to the image it stands for.
fn thumbnail_of(meta: &[u8], primary: u32) -> Option<u32> {
    let iref = child(meta, b"iref")?;
    let version = *iref.first()?;
    let width = if version == 0 { 2 } else { 4 };
    for r in boxes(iref.get(4..)?).filter(|r| &r.kind == b"thmb") {
        let body = r.body;
        // from_item_ID, reference_count u16, then that many to_item_IDs
        let get = |at: usize| match version {
            0 => u16_at(body, at).map(u32::from),
            _ => u32_at(body, at),
        };
        let from = get(0)?;
        let n = u16_at(body, width)?.min(64) as usize;
        if (0..n).any(|k| get(width + 2 + k * width) == Some(primary)) {
            return Some(from);
        }
    }
    None
}

/// An item's turn properties: the `irot` angle (0 when none) and the `imir` axis, if any.
fn turn_of(props: &[&Box]) -> (u8, Option<u8>) {
    let byte = |kind: &[u8; 4]| {
        props
            .iter()
            .find(|p| &p.kind == kind)
            .and_then(|p| p.body.first().copied())
    };
    (
        byte(b"irot").map_or(0, |a| a & 3),
        byte(b"imir").map(|a| a & 1),
    )
}

/// An item's coded (`ispe`) and cropped (`clap`) sizes from its properties. A crop that is not
/// whole, positive and inside `ispe` gives no size at all (a crop the decoder may read
/// differently is how a small size hides a huge one).
fn sized(props: &[&Box]) -> Option<((u32, u32), (u32, u32))> {
    let ispe = props.iter().find(|p| &p.kind == b"ispe")?;
    let coded = (u32_at(ispe.body, 4)?, u32_at(ispe.body, 8)?);
    let Some(clap) = props.iter().find(|p| &p.kind == b"clap") else {
        return Some((coded, coded));
    };
    // widthN/widthD, heightN/heightD
    let whole = |n: usize| {
        let (a, b) = (u32_at(clap.body, n)?, u32_at(clap.body, n + 4)?);
        (b != 0 && a % b == 0).then(|| a / b)
    };
    let (cw, ch) = (whole(0)?, whole(8)?);
    (cw > 0 && ch > 0 && cw <= coded.0 && ch <= coded.1).then_some((coded, (cw, ch)))
}

/// The primary image's size and turn, `None` when the container is not what this reads (the OS
/// decoder is then asked for the size).
pub fn info(bytes: &[u8]) -> Option<Info> {
    let meta = boxes(bytes).find(|b| &b.kind == b"meta")?.body.get(4..)?;
    let pitm = child(meta, b"pitm")?;
    let primary = match *pitm.first()? {
        0 => u32::from(u16_at(pitm, 4)?),
        _ => u32_at(pitm, 4)?,
    };
    let iprp = child(meta, b"iprp")?;
    let ipco: Vec<Box> = boxes(child(iprp, b"ipco")?).collect();
    let ipma = child(iprp, b"ipma")?;
    // ipma: version, flags (bit 0: 15-bit property indexes), then the entries
    let (version, flags) = (*ipma.first()?, *ipma.get(3)?);
    let mut at = 8;
    let mut assoc: Vec<(u32, &Box)> = Vec::new();
    for _ in 0..u32_at(ipma, 4)?.min(MAX_BOXES as u32) {
        let id = match version {
            0 => {
                at += 2;
                u32::from(u16_at(ipma, at - 2)?)
            }
            _ => {
                at += 4;
                u32_at(ipma, at - 4)?
            }
        };
        let n = *ipma.get(at)?;
        at += 1;
        for _ in 0..n {
            let index = match flags & 1 {
                0 => {
                    at += 1;
                    usize::from(*ipma.get(at - 1)? & 0x7f)
                }
                _ => {
                    at += 2;
                    usize::from(u16_at(ipma, at - 2)? & 0x7fff)
                }
            };
            if index > 0 {
                assoc.push((id, ipco.get(index - 1)?));
            }
        }
    }
    let props_of = |item: u32| -> Vec<&Box> {
        assoc
            .iter()
            .filter(|(id, _)| *id == item)
            .map(|(_, p)| *p)
            .collect()
    };
    let props = props_of(primary);
    let (coded, (mut w, mut h)) = sized(&props)?;
    // the thumbnail is the image's own only when it turns the same way (irot, imir: else the OS
    // would show it a quarter turn off) and is not bigger than the image
    let thumb = thumbnail_of(meta, primary).and_then(|t| {
        let theirs = props_of(t);
        let (_, (tw, th)) = sized(&theirs)?;
        let fits = u64::from(tw) * u64::from(th) <= u64::from(w) * u64::from(h);
        let like = turn_of(&theirs) == turn_of(&props);
        (like && fits && tw > 0 && th > 0 && tw.max(th) <= MAX_THUMB_SIDE).then_some((tw, th))
    });
    let unturned = (w, h);
    let mut exif_orientation = 1;
    if let Some(irot) = props.iter().find(|p| &p.kind == b"irot") {
        // the angle in units of 90° counter-clockwise
        (exif_orientation, (w, h)) = match irot.body.first()? & 3 {
            1 => (8, (h, w)),
            2 => (3, (w, h)),
            3 => (6, (h, w)),
            _ => (1, (w, h)),
        };
    }
    (w > 0 && h > 0).then_some(Info {
        width: w,
        height: h,
        coded,
        thumb,
        unturned,
        exif_orientation,
    })
}

/// Where in `bytes` each turn property (`irot`) keeps its angle. `None`: there is none, or the
/// file also mirrors (`imir`: the two together depend on their order).
pub fn turns(bytes: &[u8]) -> Option<Vec<usize>> {
    let meta = boxes(bytes).find(|b| &b.kind == b"meta")?.body.get(4..)?;
    let ipco = child(child(meta, b"iprp")?, b"ipco")?;
    if boxes(ipco).any(|b| &b.kind == b"imir") {
        return None;
    }
    let at: Vec<usize> = boxes(ipco)
        .filter(|b| &b.kind == b"irot" && !b.body.is_empty())
        .map(|b| b.body.as_ptr() as usize - bytes.as_ptr() as usize)
        .collect();
    (!at.is_empty()).then_some(at)
}

#[cfg(test)]
#[path = "sniff_tests.rs"]
mod tests;
