// SPDX-License-Identifier: GPL-3.0-or-later
//! The tree to parameterised SQL (AC-SR-4). The statement's text is built from constants only;
//! every value from the query — words, numbers, paths — travels as a bound parameter, in the
//! order its `?` appears.
use std::path::{Path, PathBuf};

use rusqlite::types::Value;

use super::ast::*;
use crate::db::Root;
use crate::pathbytes;
use lucidra_media::image::Format;

/// The date an asset is shown under: the Timeline's ([`crate::catalog::item_date`]).
pub use crate::catalog::DATE_SQL as DATE;

/// A condition on `assets a` and its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Sql {
    pub cond: String,
    pub params: Vec<Value>,
}

/// The condition of `q`; `None` when the query can match nothing.
pub fn compile(q: &Query, roots: &[Root]) -> Option<Sql> {
    let (cond, params) = expr(q.expr.as_ref()?, roots);
    Some(Sql { cond, params })
}

type Piece = (String, Vec<Value>);

/// The FTS5 match string of a text: every word quoted (so no FTS operator in the user's text
/// means anything), the last one a prefix.
pub fn fts(t: &Text) -> String {
    let quoted: Vec<String> = t.words.iter().map(|w| w.replace('"', "\"\"")).collect();
    format!("\"{}\"*", quoted.join(" "))
}

const IN_FTS: &str = "a.rowid IN (SELECT rowid FROM search_fts WHERE search_fts MATCH ?)";
const NOT_IN_FTS: &str = "a.rowid NOT IN (SELECT rowid FROM search_fts WHERE search_fts MATCH ?)";

fn expr(e: &Expr, roots: &[Root]) -> Piece {
    match e {
        Expr::Text(t) => (IN_FTS.into(), vec![fts(t).into()]),
        Expr::Filter(f) => filter(f, roots),
        Expr::Not(inner) => match &**inner {
            Expr::Text(t) => (NOT_IN_FTS.into(), vec![fts(t).into()]),
            Expr::Filter(Filter::Tag(id)) => (
                "a.id NOT IN (SELECT asset_id FROM tags WHERE tag = ? AND rejected = 0)".into(),
                vec![Value::Text(id.clone())],
            ),
            // (a row without the column is not "not" it: a NULL condition counts as false first)
            other => {
                let (c, p) = expr(other, roots);
                (format!("NOT coalesce(({c}), 0)"), p)
            }
        },
        Expr::And(list) => {
            // the plain words go to the index as one match (one pass over its lists)
            let texts: Vec<String> = list
                .iter()
                .filter_map(|e| match e {
                    Expr::Text(t) => Some(fts(t)),
                    _ => None,
                })
                .collect();
            let mut parts: Vec<Piece> = Vec::new();
            if !texts.is_empty() {
                parts.push((IN_FTS.into(), vec![texts.join(" AND ").into()]));
            }
            parts.extend(
                list.iter()
                    .filter(|e| !matches!(e, Expr::Text(_)))
                    .map(|e| expr(e, roots)),
            );
            join(parts, " AND ")
        }
        Expr::Or(list) => join(list.iter().map(|e| expr(e, roots)).collect(), " OR "),
    }
}

fn join(parts: Vec<Piece>, by: &str) -> Piece {
    let cond: Vec<String> = parts.iter().map(|p| p.0.clone()).collect();
    let params = parts.into_iter().flat_map(|p| p.1).collect();
    (format!("({})", cond.join(by)), params)
}

fn real(v: f64) -> Value {
    Value::Real(v)
}

/// `col op ?`.
fn compare(col: &str, c: Cmp) -> Piece {
    let op = match c.op {
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Eq => "=",
        Op::Ge => ">=",
        Op::Gt => ">",
    };
    (format!("{col} {op} ?"), vec![real(c.value)])
}

fn strings(list: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<Value> {
    list.into_iter()
        .map(|s| Value::Text(s.as_ref().to_string()))
        .collect()
}

fn marks(n: usize) -> String {
    vec!["?"; n].join(", ")
}

/// `col LIKE %v%` with `v`'s own `%`, `_` and `\` taken literally.
fn contains(col: &str, v: &str) -> Piece {
    let mut esc = String::with_capacity(v.len() + 2);
    esc.push('%');
    for c in v.chars() {
        if matches!(c, '%' | '_' | '\\') {
            esc.push('\\');
        }
        esc.push(c);
    }
    esc.push('%');
    (format!("{col} LIKE ? ESCAPE '\\'"), vec![Value::Text(esc)])
}

fn filter(f: &Filter, roots: &[Root]) -> Piece {
    match f {
        Filter::Type(list) => {
            let parts = list
                .iter()
                .map(|t| match t {
                    Type::Image => ("a.kind = 'image'".to_string(), vec![]),
                    Type::Video => ("a.kind = 'video'".to_string(), vec![]),
                    Type::Audio => ("a.kind = 'audio'".to_string(), vec![]),
                    Type::Raw => {
                        let exts = Format::Raw.extensions();
                        (
                            format!(
                                "(a.kind = 'image' AND lower(a.ext) IN ({}))",
                                marks(exts.len())
                            ),
                            strings(exts.iter()),
                        )
                    }
                    Type::Gif => {
                        let exts = Format::Gif.extensions();
                        (
                            format!("lower(a.ext) IN ({})", marks(exts.len())),
                            strings(exts.iter()),
                        )
                    }
                })
                .collect();
            join(parts, " OR ")
        }
        Filter::Ext(list) => (
            format!("lower(a.ext) IN ({})", marks(list.len())),
            strings(list),
        ),
        Filter::Date { from, to } => {
            let mut cond = Vec::new();
            let mut params = Vec::new();
            if let Some(f) = from {
                cond.push(format!("{DATE} >= ?"));
                params.push(Value::Integer(*f));
            }
            if let Some(t) = to {
                cond.push(format!("{DATE} < ?"));
                params.push(Value::Integer(*t));
            }
            (format!("({})", cond.join(" AND ")), params)
        }
        Filter::Orient(o) => (
            match o {
                Orient::Portrait => "a.height > a.width",
                Orient::Landscape => "a.width > a.height",
                Orient::Square => "(a.width = a.height AND a.width > 0)",
            }
            .into(),
            vec![],
        ),
        Filter::Ratio(c) if c.op == Op::Eq => (
            "a.aspect BETWEEN ? AND ?".into(),
            vec![real(c.value * 0.98), real(c.value * 1.02)],
        ),
        Filter::Ratio(c) if c.op == Op::Ge && (c.value - 2.2).abs() < 1e-9 => (
            "(a.aspect >= ? AND a.id NOT IN (SELECT asset_id FROM tags WHERE tag = 'ultrawide' AND rejected = 1))".into(),
            vec![real(c.value)],
        ),
        Filter::Ratio(c) => compare("a.aspect", *c),
        Filter::Res(c) if c.op == Op::Eq => {
            // the class up to the next one (the biggest has no next)
            let next = CLASSES
                .iter()
                .map(|(_, px)| f64::from(*px))
                .find(|px| *px > c.value);
            let long = "max(a.width, a.height)";
            match next {
                Some(n) => (
                    format!("({long} >= ? AND {long} < ?)"),
                    vec![real(c.value), real(n)],
                ),
                None => (format!("{long} >= ?"), vec![real(c.value)]),
            }
        }
        Filter::Res(c) => compare("max(a.width, a.height)", *c),
        Filter::Width(c) => compare("a.width", *c),
        Filter::Height(c) => compare("a.height", *c),
        Filter::Camera(v) => contains("a.camera_model", v),
        Filter::Lens(v) => contains("a.lens", v),
        Filter::Artist(v) => contains("a.artist", v),
        Filter::Album(v) => contains("a.album", v),
        Filter::Duration(c) => compare("a.duration_ms", *c),
        Filter::Size(c) => compare("a.size", *c),
        Filter::In(v) => inside(v, roots),
        Filter::Is(Flag::Favorite) => ("a.favorite = 1".into(), vec![]),
        Filter::Is(Flag::Screenshot) => (
            "(a.is_screenshot = 1 AND a.id NOT IN (SELECT asset_id FROM tags WHERE tag = 'screenshot' AND rejected = 1))"
                .into(),
            vec![],
        ),
        Filter::Is(Flag::Selfie) => (
            "(a.is_selfie = 1 AND a.id NOT IN (SELECT asset_id FROM tags WHERE tag = 'selfie' AND rejected = 1))"
                .into(),
            vec![],
        ),
        Filter::Is(Flag::Burst) => (
            "(a.burst_id IS NOT NULL AND a.id NOT IN (SELECT asset_id FROM tags WHERE tag = 'burst' AND rejected = 1))"
                .into(),
            vec![],
        ),
        Filter::Is(Flag::Panorama) => (
            "(a.kind = 'image' AND a.width > 0 AND a.height > 0 \
             AND (a.width >= 3.4 * a.height OR a.height >= 3.4 * a.width) \
             AND a.id NOT IN (SELECT asset_id FROM tags WHERE tag = 'panorama' AND rejected = 1))"
                .into(),
            vec![],
        ),
        Filter::Tag(id) => (
            "a.id IN (SELECT asset_id FROM tags WHERE tag = ? AND rejected = 0)".into(),
            vec![Value::Text(id.clone())],
        ),
        Filter::Person(name) => (
            "EXISTS (SELECT 1 FROM faces f JOIN people p ON p.id = f.person_id \
             WHERE f.asset_id = a.id AND p.hidden = 0 AND p.name IS NOT NULL \
             AND lower(p.name) = lower(?))"
                .into(),
            vec![Value::Text(name.clone())],
        ),
    }
}

/// The bytes just past every path that starts with `prefix` (the range's end).
fn after(prefix: &[u8]) -> Vec<u8> {
    let mut end = prefix.to_vec();
    while let Some(last) = end.pop() {
        if last < 0xFF {
            end.push(last + 1);
            break;
        }
    }
    end
}

/// `in:` — the files under a folder: either a library root and a path inside it, or a bare
/// folder name (`in:"Wadi Rum"`: any folder of that name, at any depth). Paths are stored as the
/// OS's own bytes with its own separator, so the range compares bytes and the typed `/` and `\`
/// are both turned into the separator first.
// ponytail: byte ranges are case-sensitive; Windows paths should match without case — store a
// folded copy of `rel_path` (or register a fold function on the reader) when that matters.
fn inside(v: &str, roots: &[Root]) -> Piece {
    inside_with(v, roots, std::path::MAIN_SEPARATOR)
}

/// [`inside`] for a library whose paths use `sep` (tests run both on any platform).
pub(crate) fn inside_with(v: &str, roots: &[Root], sep: char) -> Piece {
    let norm = v.replace('\\', "/");
    let want = Path::new(norm.trim_end_matches('/'));
    let sep_s = sep.to_string();
    let bytes = |s: String| pathbytes::to_bytes(Path::new(&s));
    let mut cond: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    for root in roots {
        let rp: PathBuf = root.path.to_string_lossy().replace('\\', "/").into();
        if rp.starts_with(want) {
            // the root itself, or a folder holding it
            cond.push("p.root_id = ?".into());
            params.push(Value::Integer(root.id));
        } else if let Ok(rel) = want.strip_prefix(&rp) {
            let names: Vec<_> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect();
            let lo = bytes(format!("{}{sep}", names.join(&sep_s)));
            cond.push("(p.root_id = ? AND p.rel_path >= ? AND p.rel_path < ?)".into());
            params.extend([
                Value::Integer(root.id),
                Value::Blob(lo.clone()),
                Value::Blob(after(&lo)),
            ]);
        }
    }
    // a bare name (no root, no drive): the folder of that name anywhere under a root
    let bare = !norm.starts_with('/') && norm.as_bytes().get(1) != Some(&b':') && !norm.is_empty();
    if bare {
        let name = norm.trim_matches('/').replace('/', &sep_s);
        let top = bytes(format!("{name}{sep}"));
        cond.push("(p.rel_path >= ? AND p.rel_path < ?)".into());
        params.extend([Value::Blob(top.clone()), Value::Blob(after(&top))]);
        cond.push("instr(p.rel_path, ?) > 0".into());
        params.push(Value::Blob(bytes(format!("{sep}{name}{sep}"))));
        // a library folder of that name is the folder itself
        for root in roots.iter().filter(|r| {
            r.path
                .to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
                .ends_with(&format!("/{}", norm.trim_matches('/')))
        }) {
            cond.push("p.root_id = ?".into());
            params.push(Value::Integer(root.id));
        }
    }
    if cond.is_empty() {
        return ("0".into(), vec![]);
    }
    (
        format!(
            "EXISTS (SELECT 1 FROM asset_paths p WHERE p.asset_id = a.id AND ({}))",
            cond.join(" OR ")
        ),
        params,
    )
}
