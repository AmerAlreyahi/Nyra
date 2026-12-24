// SPDX-License-Identifier: GPL-3.0-or-later
//! Finding, ordering and tagging audio files; the open dialog.

use super::*;

/// The system's file or folder dialog (rfd: a portal / zenity on Linux, the native one on
/// Windows and macOS), then the picks to queue and play.
// ponytail: the dialog has no parent window (not modal to Lucidra's); pass the window handle
// once iced exposes it to tasks without a window id round trip.
pub(super) fn pick(folder: bool) -> Task<Msg> {
    let s = crate::i18n::s();
    let dialog = rfd::AsyncFileDialog::new();
    Task::perform(
        async move {
            match folder {
                true => (dialog.set_title(s.dialog_folder).pick_folders().await)
                    .map(|h| h.into_iter().map(|h| h.path().to_path_buf()).collect()),
                false => (dialog.set_title(s.dialog_files))
                    .add_filter(s.dialog_filter, tags::EXTENSIONS)
                    .pick_files()
                    .await
                    .map(|h| h.into_iter().map(|h| h.path().to_path_buf()).collect()),
            }
        },
        |picked: Option<Vec<PathBuf>>| Msg::Open(picked.unwrap_or_default(), true),
    )
}

/// The audio files among `paths`: files as they are (if audio), folders walked (depth ≤
/// `MAX_DEPTH`, ≤ `MAX_FILES`), each folder's files in name order, sub-folders after.
pub fn find_audio(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths {
        if out.len() >= MAX_FILES {
            break;
        }
        if path.is_dir() {
            walk(path, 0, &mut out);
        } else if path.is_file() && tags::is_audio(path) {
            // (regular files only: a FIFO or a device named .mp3 would block the readers)
            out.push(path.clone());
        }
    }
    out
}

pub(super) fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        // (symlinked folders are not followed: no loops; a symlinked file counts when it points
        // at a regular file; FIFOs, sockets and devices never)
        let path = e.path();
        if kind.is_dir() {
            dirs.push(path);
        } else if tags::is_audio(&path) && (kind.is_file() || (kind.is_symlink() && path.is_file()))
        {
            files.push(path);
        }
    }
    files.sort_by_cached_key(|p| natural_key(p));
    dirs.sort_by_cached_key(|p| natural_key(p));
    for f in files {
        if out.len() >= MAX_FILES {
            return;
        }
        out.push(f);
    }
    if depth < MAX_DEPTH {
        for d in dirs {
            walk(&d, depth + 1, out);
        }
    }
}

/// A file name for sorting: case-folded, numbers by value ("2 x" before "10 x").
pub(super) fn natural_key(p: &Path) -> Vec<(u64, String)> {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut key = Vec::new();
    let mut digits = String::new();
    let mut rest = String::new();
    for ch in name.chars() {
        if ch.is_ascii_digit() {
            if !rest.is_empty() {
                key.push((u64::MAX, std::mem::take(&mut rest)));
            }
            digits.push(ch);
        } else {
            if !digits.is_empty() {
                key.push((digits.parse().unwrap_or(u64::MAX), String::new()));
                digits.clear();
            }
            rest.push(ch);
        }
    }
    if !digits.is_empty() {
        key.push((digits.parse().unwrap_or(u64::MAX), String::new()));
    }
    if !rest.is_empty() {
        key.push((u64::MAX, rest));
    }
    key
}

/// Reads the tags of `paths` on one worker thread, in order, in batches (one folder lookup
/// for cover images per folder).
pub(super) fn read_tags(paths: Vec<PathBuf>, first: usize) -> Task<Msg> {
    if paths.is_empty() {
        return Task::none();
    }
    let (to, from) = mpsc::unbounded();
    let _ = std::thread::Builder::new()
        .name("lucidra-tags".into())
        .spawn(move || {
            let mut folder: Option<(PathBuf, Option<PathBuf>)> = None;
            let mut batch = Vec::with_capacity(32);
            for (k, path) in paths.into_iter().enumerate() {
                if let Some(t) = crate::servers::tags(&path) {
                    batch.push((first + k, path, t));
                    continue;
                }
                let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
                if folder.as_ref().is_none_or(|(d, _)| *d != dir) {
                    let cover = lucidra_core::folder_art::shared().get(&dir);
                    folder = Some((dir, cover));
                }
                let cover = folder.as_ref().and_then(|(_, c)| c.as_deref());
                let t = tags::read(&path, cover);
                batch.push((first + k, path, t));
                if batch.len() == 32 && to.unbounded_send(std::mem::take(&mut batch)).is_err() {
                    return;
                }
            }
            if !batch.is_empty() {
                let _ = to.unbounded_send(batch);
            }
        });
    Task::run(from, Msg::Tagged)
}
