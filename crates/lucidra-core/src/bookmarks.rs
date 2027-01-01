// SPDX-License-Identifier: GPL-3.0-or-later
//! The moments kept in films (docs/specs/bookmarks.md): `bookmarks.toml` beside the settings, on this computer only.
//! The films themselves are never written to.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A moment: its place (s) and its name, if it was given one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub at: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// A film with moments: where it was last seen, and its size, by which it is known again after it moved.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Film {
    path: String,
    size: u64,
    marks: Vec<Mark>,
}

/// All of them, the film last marked first.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmarks {
    film: Vec<Film>,
}

/// Two moments this near (s) are one.
pub const NEAR: f64 = 0.5;
/// The most moments of a film, the most films, the longest name.
pub const MAX_MARKS: usize = 500;
pub const MAX_FILMS: usize = 2000;
pub const MAX_NAME: usize = 120;

/// The file: beside the settings.
pub fn path() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("bookmarks.toml"))
}

/// Keeps moments in order, real and in range, one for each place.
fn tidy(marks: &mut Vec<Mark>) {
    marks.retain(|m| m.at.is_finite() && (0.0..1e7).contains(&m.at));
    for m in marks.iter_mut() {
        m.name = named(&m.name);
    }
    marks.sort_by(|a, b| a.at.total_cmp(&b.at));
    marks.dedup_by(|b, a| (b.at - a.at).abs() < 1e-3);
    marks.truncate(MAX_MARKS);
}

/// A name as it is kept: one line, no spaces at its ends, not endless.
pub fn named(typed: &str) -> String {
    let line: String = typed
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    line.trim().chars().take(MAX_NAME).collect()
}

/// A moment for `at`, in its place among `marks`: which it is, and whether it is new (no second one is made beside
/// one that is there). `None`: no more fit.
pub fn add(marks: &mut Vec<Mark>, at: f64) -> Option<(usize, bool)> {
    let at = at.max(0.0);
    if let Some(i) = marks.iter().position(|m| (m.at - at).abs() < NEAR) {
        return Some((i, false));
    }
    if marks.len() >= MAX_MARKS || !at.is_finite() {
        return None;
    }
    let i = marks.partition_point(|m| m.at < at);
    let name = String::new();
    marks.insert(i, Mark { at, name });
    Some((i, true))
}

impl Bookmarks {
    /// What the file says. One that does not read is put aside as `bookmarks.toml.corrupt`, never written over.
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        let text = String::from_utf8_lossy(&bytes);
        match toml::from_str::<Self>(&text) {
            Ok(mut all) => {
                for f in &mut all.film {
                    tidy(&mut f.marks);
                }
                all.film.retain(|f| !f.marks.is_empty());
                all
            }
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension("toml.corrupt"));
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let body = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::settings::write_private(
            path,
            &format!("# The moments you kept in videos.\n\n{body}"),
        )
    }

    /// The film at `path`, or one of the same size and file name that is no longer where it was.
    fn find(&self, path: &str, size: u64) -> Option<usize> {
        let name = |p: &str| p.rsplit(['/', '\\']).next().map(str::to_owned);
        (self.film.iter().position(|f| f.path == path)).or_else(|| {
            self.film.iter().position(|f| {
                size > 0
                    && f.size == size
                    && name(&f.path) == name(path)
                    && !Path::new(&f.path).exists()
            })
        })
    }

    /// The moments of a film, in order.
    pub fn of(&self, path: &str, size: u64) -> Vec<Mark> {
        self.find(path, size)
            .map(|i| self.film[i].marks.clone())
            .unwrap_or_default()
    }

    /// A film's moments are these now; with none it is forgotten.
    pub fn set(&mut self, path: &str, size: u64, mut marks: Vec<Mark>) {
        if let Some(i) = self.find(path, size) {
            self.film.remove(i);
        }
        tidy(&mut marks);
        if !marks.is_empty() {
            let path = path.to_owned();
            self.film.insert(0, Film { path, size, marks });
            self.film.truncate(MAX_FILMS);
        }
    }
}

#[cfg(test)]
#[path = "bookmarks_tests.rs"]
mod tests;
