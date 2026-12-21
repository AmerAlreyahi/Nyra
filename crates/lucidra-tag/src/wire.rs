// SPDX-License-Identifier: GPL-3.0-or-later
//! The tagging helper's frames (ADR 0022 §4; the framing, hello and cancel are
//! `lucidra_core::helper::wire`). Protocol 3.
//!
//! Request: `[id u64][op u8]…`. `OP_TAG`: `[thumb path][old phash: u8 0 | 1 + u64][want u8]`.
//! `OP_INFO`: nothing. Reply: `[id][STATUS_OK][kind u8]…` (a tagged reply ends with the faces:
//! `[n u32]` × `[x y w h f32][px u32][score f32][128 × f32]`) or `[id][STATUS_ERR][code u8][message]`.
use std::path::{Path, PathBuf};

use lucidra_core::helper::wire::{self, Decoder, Encoder, STATUS_ERR, STATUS_OK};

pub const PROTOCOL: u32 = 3;
/// The largest frame either side accepts (a request is a path, a reply a few tags).
pub const MAX_FRAME: usize = 1 << 20;

pub const OP_TAG: u8 = 1;
pub const OP_INFO: u8 = 2;

/// `want` bits.
pub const WANT_CATEGORIES: u8 = 1;
pub const WANT_FACES: u8 = 2;

const R_TAGGED: u8 = 1;
const R_UNCHANGED: u8 = 2;
const R_INFO: u8 = 3;

/// Why the helper gave no tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// The path is not under `--cache` (or is not a plain UTF-8 path): nothing was opened.
    Refused = 1,
    /// The thumbnail is missing or does not decode.
    Unreadable = 2,
    /// The model is missing, short or not one tract can load.
    Model = 3,
}

/// One request (what the app sends).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    pub op: Op,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Tag {
        thumb: PathBuf,
        /// The perceptual hash the item's tags were made from (`assets.phash`).
        old_phash: Option<u64>,
        want: u8,
        /// A larger cached rendition (its path and long side) to align and embed faces from; the
        /// detector still reads `thumb` (docs/research/2026-12-22-feature-study.md, People).
        hi: Option<(PathBuf, u32)>,
    },
    Info,
}

/// One tag: a category id and the cosine it scored.
#[derive(Debug, Clone, PartialEq)]
pub struct Scored {
    pub id: String,
    pub score: f32,
}

/// One face found in the 320 thumbnail (AC-PEOPLE-2): the box as shares of the upright picture,
/// its short side in thumbnail pixels, the detector's score and the L2-normalised SFace embedding.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub px: u32,
    pub score: f32,
    pub embedding: Vec<f32>,
}

/// The length of a face embedding.
pub const FACE_DIM: usize = 128;

/// What the helper answers.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Tagged {
        phash: u64,
        tags: Vec<Scored>,
        /// Only when `WANT_FACES` was asked (empty: none found).
        faces: Vec<Face>,
    },
    /// The pixels are the ones the tags were made from (within 4 bits): nothing was run.
    Unchanged {
        phash: u64,
    },
    Info(Info),
    Err {
        code: Code,
        message: String,
    },
}

/// What a helper says of itself (the priority tests ask).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    /// `getpriority` (Unix); 0 elsewhere.
    pub nice: i32,
    /// Linux `ioprio_get` class (3 = idle); 0 elsewhere.
    pub io_class: u32,
    /// Threads in the process (Linux; 0 elsewhere).
    pub threads: u32,
    /// Windows: the priority class is IDLE.
    pub idle_class: bool,
}

pub fn encode_hello() -> Vec<u8> {
    wire::hello_frame(
        PROTOCOL,
        env!("CARGO_PKG_VERSION"),
        lucidra_build_id::BUILD_ID,
    )
}

pub fn encode_request(r: &Request) -> Vec<u8> {
    let mut e = Encoder::new();
    e.u64(r.id);
    match &r.op {
        Op::Tag {
            thumb,
            old_phash,
            want,
            hi,
        } => {
            e.u8(OP_TAG);
            e.path(thumb);
            match old_phash {
                Some(p) => {
                    e.u8(1);
                    e.u64(*p);
                }
                None => e.u8(0),
            }
            e.u8(*want);
            match hi {
                Some((path, side)) => {
                    e.u8(1);
                    e.path(path);
                    e.u32(*side);
                }
                None => e.u8(0),
            }
        }
        Op::Info => e.u8(OP_INFO),
    }
    e.buf
}

pub fn decode_request(buf: &[u8]) -> Option<Request> {
    let mut d = Decoder::new(buf);
    let id = d.u64()?;
    let op = match d.u8()? {
        OP_TAG => {
            let thumb = d.path()?;
            let old_phash = match d.u8()? {
                0 => None,
                1 => Some(d.u64()?),
                _ => return None,
            };
            let want = d.u8()?;
            let hi = match d.u8()? {
                0 => None,
                1 => Some((d.path()?, d.u32()?)),
                _ => return None,
            };
            Op::Tag {
                thumb,
                old_phash,
                want,
                hi,
            }
        }
        OP_INFO => Op::Info,
        _ => return None,
    };
    Some(Request { id, op })
}

pub fn encode_reply(id: u64, r: &Reply) -> Vec<u8> {
    let mut e = Encoder::new();
    e.u64(id);
    match r {
        Reply::Tagged { phash, tags, faces } => {
            e.u8(STATUS_OK);
            e.u8(R_TAGGED);
            e.u64(*phash);
            e.u32(tags.len() as u32);
            for t in tags {
                e.bytes(t.id.as_bytes());
                e.u32(t.score.to_bits());
            }
            e.u32(faces.len() as u32);
            for f in faces {
                for v in [f.x, f.y, f.w, f.h] {
                    e.u32(v.to_bits());
                }
                e.u32(f.px);
                e.u32(f.score.to_bits());
                for v in f.embedding.iter().take(FACE_DIM) {
                    e.u32(v.to_bits());
                }
            }
        }
        Reply::Unchanged { phash } => {
            e.u8(STATUS_OK);
            e.u8(R_UNCHANGED);
            e.u64(*phash);
        }
        Reply::Info(i) => {
            e.u8(STATUS_OK);
            e.u8(R_INFO);
            e.u32(i.nice as u32);
            e.u32(i.io_class);
            e.u32(i.threads);
            e.u8(u8::from(i.idle_class));
        }
        Reply::Err { code, message } => {
            e.u8(STATUS_ERR);
            e.u8(*code as u8);
            e.bytes(message.as_bytes());
        }
    }
    e.buf
}

/// The reply to request `id` (`None`: not a frame of this protocol or for another request).
pub fn decode_reply(id: u64, buf: &[u8]) -> Option<Reply> {
    let mut d = Decoder::new(buf);
    if d.u64()? != id {
        return None;
    }
    match d.u8()? {
        STATUS_OK => match d.u8()? {
            R_TAGGED => {
                let phash = d.u64()?;
                let n = d.u32()? as usize;
                let mut tags = Vec::with_capacity(n.min(256));
                for _ in 0..n {
                    let id = String::from_utf8(d.bytes()?.to_vec()).ok()?;
                    tags.push(Scored {
                        id,
                        score: f32::from_bits(d.u32()?),
                    });
                }
                let nf = d.u32()? as usize;
                let mut faces = Vec::with_capacity(nf.min(256));
                for _ in 0..nf {
                    let mut f = || Some(f32::from_bits(d.u32()?));
                    let (x, y, w, h) = (f()?, f()?, f()?, f()?);
                    let px = d.u32()?;
                    let score = f32::from_bits(d.u32()?);
                    let embedding = (0..FACE_DIM)
                        .map(|_| Some(f32::from_bits(d.u32()?)))
                        .collect::<Option<Vec<_>>>()?;
                    faces.push(Face {
                        x,
                        y,
                        w,
                        h,
                        px,
                        score,
                        embedding,
                    });
                }
                Some(Reply::Tagged { phash, tags, faces })
            }
            R_UNCHANGED => Some(Reply::Unchanged { phash: d.u64()? }),
            R_INFO => Some(Reply::Info(Info {
                nice: d.u32()? as i32,
                io_class: d.u32()?,
                threads: d.u32()?,
                idle_class: d.u8()? != 0,
            })),
            _ => None,
        },
        STATUS_ERR => {
            let code = match d.u8()? {
                1 => Code::Refused,
                2 => Code::Unreadable,
                3 => Code::Model,
                _ => return None,
            };
            Some(Reply::Err {
                code,
                message: String::from_utf8_lossy(d.bytes()?).into_owned(),
            })
        }
        _ => None,
    }
}

/// A path as the helper takes it: plain UTF-8 only (a non-UTF-8 name is refused, AC-TAG-5c).
pub fn utf8(p: &Path) -> Option<&str> {
    p.to_str()
}
