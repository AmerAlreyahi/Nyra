// SPDX-License-Identifier: GPL-3.0-or-later
//! The query language's parser (PLAN.md §7, AC-SR-3, AC-SR-4): terms to a tree. Total: a token it
//! does not know, or whose value it cannot read, is searched as text; nothing is an error.
use super::ast::*;
use super::lexer::{self, Term, Tok};

/// Parses `input`. AND binds tighter than `OR`; `-` negates a term.
pub fn parse(input: &str) -> Query {
    let mut groups: Vec<Vec<Expr>> = vec![Vec::new()];
    for tok in lexer::lex(input) {
        match tok {
            Tok::Or => groups.push(Vec::new()),
            Tok::Term(t) => {
                if let Some(e) = expr(t) {
                    groups.last_mut().expect("one group").push(e);
                }
            }
        }
    }
    let mut ors: Vec<Expr> = groups
        .into_iter()
        .filter_map(|mut g| match g.len() {
            0 => None,
            1 => g.pop(),
            _ => Some(Expr::And(g)),
        })
        .collect();
    Query {
        expr: match ors.len() {
            0 => None,
            1 => ors.pop(),
            _ => Some(Expr::Or(ors)),
        },
    }
}

fn expr(t: Term) -> Option<Expr> {
    let inner = match &t.key {
        Some(k) if k == "tag" => match crate::categories::resolve(&t.value) {
            Some(c) => c.expr(),
            None => text(&format!("{k}:{}", t.value), false)?,
        },
        Some(k) => match filter(k, &t.value) {
            Some(f) => Expr::Filter(f),
            // (an unknown token, or a value it cannot read: its own text)
            None => text(&format!("{k}:{}", t.value), false)?,
        },
        None => text(&t.value, t.quoted)?,
    };
    Some(match t.neg {
        true => Expr::Not(Box::new(inner)),
        false => inner,
    })
}

/// Words of `s` that hold a letter or digit (the index has nothing for the rest).
fn text(s: &str, phrase: bool) -> Option<Expr> {
    let keep = |w: &&str| w.chars().any(char::is_alphanumeric);
    let words: Vec<String> = match phrase {
        true => s
            .split_whitespace()
            .filter(keep)
            .map(String::from)
            .collect(),
        // (a bare word is one: `IMG_2024.jpg` stays whole, the index splits it)
        false => Some(s).filter(keep).map(String::from).into_iter().collect(),
    };
    (!words.is_empty()).then_some(Expr::Text(Text { words }))
}

fn filter(key: &str, v: &str) -> Option<Filter> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    Some(match key {
        "type" => Filter::Type(
            v.split(',')
                .map(|t| match t.trim().to_lowercase().as_str() {
                    "image" | "photo" => Some(Type::Image),
                    "video" => Some(Type::Video),
                    "audio" | "music" => Some(Type::Audio),
                    "raw" => Some(Type::Raw),
                    "gif" => Some(Type::Gif),
                    _ => None,
                })
                .collect::<Option<_>>()?,
        ),
        "ext" => Filter::Ext(
            v.split(',')
                .map(|e| {
                    let e = e.trim().trim_start_matches('.').to_lowercase();
                    (!e.is_empty() && e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric()))
                        .then_some(e)
                })
                .collect::<Option<_>>()?,
        ),
        // (`year:2020..2023`: the range is `date:`'s)
        "year" if v.contains("..") => date(v).filter(|_| v.split("..").all(|y| y.len() == 4))?,
        "year" => {
            let (from, to) = span(v).filter(|_| v.len() == 4)?;
            Filter::Date {
                from: Some(from),
                to: Some(to),
            }
        }
        "date" => date(v)?,
        "orient" => Filter::Orient(match v.to_lowercase().as_str() {
            "portrait" => Orient::Portrait,
            "landscape" => Orient::Landscape,
            "square" => Orient::Square,
            _ => return None,
        }),
        "ratio" => {
            let (op, rest) = op(v);
            let value = match rest.split_once(':') {
                Some((a, b)) => number(a)? / number(b).filter(|b| *b > 0.0)?,
                None => number(rest)?,
            };
            Filter::Ratio(Cmp { op, value })
        }
        "is" => match v.to_lowercase().as_str() {
            "favorite" | "favourite" => Filter::Is(Flag::Favorite),
            "screenshot" => Filter::Is(Flag::Screenshot),
            "selfie" => Filter::Is(Flag::Selfie),
            "burst" => Filter::Is(Flag::Burst),
            "panorama" => Filter::Is(Flag::Panorama),
            "ultrawide" => Filter::Ratio(Cmp {
                op: Op::Ge,
                value: 2.2,
            }),
            "superwide" => Filter::Ratio(Cmp {
                op: Op::Ge,
                value: 3.4,
            }),
            _ => return None,
        },
        "res" => {
            let (op, rest) = op(v);
            let name = rest.to_lowercase();
            let (_, px) = CLASSES.iter().find(|(n, _)| *n == name)?;
            Filter::Res(Cmp {
                op,
                value: f64::from(*px),
            })
        }
        "w" | "width" => Filter::Width(cmp(v, 1.0, &[])?),
        "h" | "height" => Filter::Height(cmp(v, 1.0, &[])?),
        "camera" => Filter::Camera(v.to_string()),
        "lens" => Filter::Lens(v.to_string()),
        "in" | "folder" => Filter::In(v.to_string()),
        "artist" => Filter::Artist(v.to_string()),
        "album" => Filter::Album(v.to_string()),
        "person" => Filter::Person(v.to_string()),
        "duration" => Filter::Duration(cmp(
            v,
            1000.0,
            &[("s", 1000.0), ("m", 60_000.0), ("h", 3_600_000.0)],
        )?),
        "size" => Filter::Size(cmp(
            v,
            1.0,
            &[
                ("b", 1.0),
                ("kb", 1024.0),
                ("mb", 1_048_576.0),
                ("gb", 1_073_741_824.0),
            ],
        )?),
        _ => return None,
    })
}

/// A leading comparison operator and what follows it.
fn op(v: &str) -> (Op, &str) {
    for (s, o) in [
        (">=", Op::Ge),
        ("<=", Op::Le),
        (">", Op::Gt),
        ("<", Op::Lt),
        ("=", Op::Eq),
    ] {
        if let Some(rest) = v.strip_prefix(s) {
            return (o, rest.trim());
        }
    }
    (Op::Eq, v)
}

/// A finite, non-negative number.
fn number(s: &str) -> Option<f64> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

/// `[op]number[unit]`: the number times its unit's factor (`bare`: the factor of no unit).
fn cmp(v: &str, bare: f64, units: &[(&str, f64)]) -> Option<Cmp> {
    let (op, rest) = op(v);
    let rest = rest.to_lowercase();
    // (the longest unit that ends it: `kb` before `b`)
    let (num, factor) = units
        .iter()
        .filter_map(|(u, f)| rest.strip_suffix(u).map(|n| (n, *f, u.len())))
        .max_by_key(|(_, _, len)| *len)
        .map_or((rest.as_str(), bare), |(n, f, _)| (n, f));
    Some(Cmp {
        op,
        value: number(num)? * factor,
    })
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian; Hinnant's algorithm).
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The first day of the month after `y`-`m`.
fn next_month(y: i64, m: i64) -> i64 {
    match m {
        12 => days(y + 1, 1, 1),
        m => days(y, m + 1, 1),
    }
}

/// A `YYYY`, `YYYY-MM` or `YYYY-MM-DD`: its first instant and the first after it (UTC seconds).
fn span(s: &str) -> Option<(i64, i64)> {
    let mut p = s.trim().split('-');
    let int = |t: &str, lo: i64, hi: i64| t.parse::<i64>().ok().filter(|n| (lo..=hi).contains(n));
    let y = int(p.next()?, 1, 9999)?;
    let (a, b) = match (p.next(), p.next()) {
        (None, _) => (days(y, 1, 1), days(y + 1, 1, 1)),
        (Some(m), None) => {
            let m = int(m, 1, 12)?;
            (days(y, m, 1), next_month(y, m))
        }
        (Some(m), Some(d)) => {
            let (m, d) = (int(m, 1, 12)?, int(d, 1, 31)?);
            let a = days(y, m, d);
            // (31 February is not a date)
            (a < next_month(y, m)).then_some(())?;
            (a, a + 1)
        }
    };
    p.next().is_none().then_some((a * 86_400, b * 86_400))
}

/// `date:` — one span, or `a..b` (either end may be left out).
fn date(v: &str) -> Option<Filter> {
    match v.split_once("..") {
        None => span(v).map(|(f, t)| Filter::Date {
            from: Some(f),
            to: Some(t),
        }),
        Some((a, b)) => {
            let from = match a.trim() {
                "" => None,
                a => Some(span(a)?.0),
            };
            let to = match b.trim() {
                "" => None,
                b => Some(span(b)?.1),
            };
            (from.is_some() || to.is_some()).then_some(Filter::Date { from, to })
        }
    }
}
