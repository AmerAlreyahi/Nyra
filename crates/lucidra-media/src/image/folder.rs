// SPDX-License-Identifier: GPL-3.0-or-later
//! An image's folder (AC-VIEW-2): its supported images in natural order, or in the order the file
//! manager shows them ([`arrange`]), and where the opened one is. Blocking (one `read_dir`, and a
//! `stat` per image for an order by size or date): call it on a worker.
use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lucidra_core::folder_order::{Key, Order};

use super::{format, natural};

/// A folder listing stops here (a camera dump is a few thousand; this bounds the memory of a
/// pathological folder).
pub const MAX_FILES: usize = 100_000;

/// The images of a folder in natural order and the opened one's index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Siblings {
    pub files: Vec<PathBuf>,
    pub index: usize,
}

/// The file name the natural sort sees (lossy for a non-UTF-8 name: the order is still total).
fn name_key(path: &Path) -> natural::Key {
    natural::key(&path.file_name().unwrap_or_default().to_string_lossy())
}

/// The images beside `file` (the opened file is always in the list, even when its extension is
/// not one the listing keeps: it was opened on purpose).
pub fn siblings(file: &Path) -> io::Result<Siblings> {
    let dir = match file.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let mut files = images_in(&dir)?;
    let name = file.file_name();
    let index = match files.iter().position(|f| f.file_name() == name) {
        Some(i) => i,
        None => {
            let key = name_key(file);
            let at = files.partition_point(|f| name_key(f) < key);
            files.insert(at, dir.join(name.unwrap_or_default()));
            at
        }
    };
    Ok(Siblings { files, index })
}

impl Siblings {
    /// The same images as the file manager shows them (`None`: it did not say).
    pub fn arranged(mut self, order: Option<&Order>) -> Siblings {
        let Some(order) = order else { return self };
        let Some(opened) = self.files.get(self.index).cloned() else {
            return self;
        };
        arrange(&mut self.files, order);
        self.index = self.files.iter().position(|f| *f == opened).unwrap_or(0);
        self
    }
}

/// Puts `files` (one folder's, in natural order) in the order the file manager shows them. What
/// its window does not list (a file it hides, one that came since) goes after the rest.
pub fn arrange(files: &mut [PathBuf], order: &Order) {
    match order {
        Order::Shown(names) => {
            let at: HashMap<&OsString, usize> = names.iter().zip(0..).collect();
            let place = |f: &PathBuf| {
                let name = f.file_name().map(OsString::from);
                name.and_then(|n| at.get(&n).copied()).unwrap_or(usize::MAX)
            };
            files.sort_by_cached_key(place);
        }
        Order::By { key, reversed } => {
            // (a tie is by name, and a reversed order turns the names too: GNOME Files' rule)
            let mut keyed: Vec<(Value, PathBuf)> =
                files.iter().map(|f| (value(f, *key), f.clone())).collect();
            keyed.sort_by(|a, b| a.0.cmp(&b.0));
            if *reversed {
                keyed.reverse();
            }
            keyed.sort_by_key(|(v, _)| *v == Value::Unknown);
            for (slot, (_, file)) in files.iter_mut().zip(keyed) {
                *slot = file;
            }
        }
    }
}

/// What a file is sorted by.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Value {
    /// The name alone: the files are in its order already.
    Same,
    Number(u64),
    Text(String),
    /// Seconds from the epoch, as file managers compare them.
    Time(i64),
    /// The file does not say (it went away, its disk keeps no such date): after the rest, whichever way.
    Unknown,
}

fn value(file: &Path, key: Key) -> Value {
    let time = |t: io::Result<SystemTime>| match t {
        Ok(t) => Value::Time(match t.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
            Err(e) => -i64::try_from(e.duration().as_secs()).unwrap_or(i64::MAX),
        }),
        Err(_) => Value::Unknown,
    };
    match key {
        Key::Name => return Value::Same,
        Key::Type => return Value::Text(kind(file)),
        _ => {}
    }
    let Ok(meta) = std::fs::metadata(file) else {
        return Value::Unknown;
    };
    match key {
        Key::Size => Value::Number(meta.len()),
        Key::Modified => time(meta.modified()),
        Key::Accessed => time(meta.accessed()),
        Key::Created => time(meta.created()),
        Key::Name | Key::Type => Value::Same,
    }
}

/// The type's name as its extension tells it (two spellings of one type are one).
fn kind(file: &Path) -> String {
    let ext = file.extension().unwrap_or_default().to_string_lossy();
    let ext = ext.to_lowercase();
    match ext.as_str() {
        "jpg" | "jpe" | "jfif" => "jpeg".into(),
        "tif" => "tiff".into(),
        "heic" => "heif".into(),
        _ => ext,
    }
}

/// The supported images directly in `dir` (not its sub-folders), in natural order. Entries
/// that cannot be read are skipped; a symlink counts when it points to a file.
pub fn images_in(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        if files.len() >= MAX_FILES {
            break;
        }
        let path = entry.path();
        if !format::is_image(&path) {
            continue;
        }
        let is_file = match entry.file_type() {
            Ok(t) if t.is_symlink() => path.is_file(),
            Ok(t) => t.is_file(),
            Err(_) => false,
        };
        if is_file {
            files.push(path);
        }
    }
    files.sort_by_cached_key(|p| name_key(p));
    Ok(files)
}

#[cfg(test)]
#[path = "folder_tests.rs"]
mod tests;
