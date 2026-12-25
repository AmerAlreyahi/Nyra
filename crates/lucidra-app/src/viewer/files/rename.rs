// SPDX-License-Identifier: GPL-3.0-or-later
//! Rename (AC-TR-3): F2 turns the title pill's name into a field with the name selected without
//! its extension; Enter renames on disk in the same folder, Esc cancels, a refused name says why
//! beside the field and changes nothing.
use iced::widget::operation;
use lucidra_platform::names::{self, Rules};

use super::undo::Entry;
use super::*;

/// The name field's id (focus and selection).
pub const FIELD_ID: &str = "viewer-rename";

/// The open name field.
#[derive(Debug, Clone, PartialEq)]
pub struct Renaming {
    pub text: String,
    /// Why the last Enter changed nothing (shown beside the field until the next keystroke).
    pub refused: Option<Failure>,
}

/// Where a name's stem ends in characters: before the last dot (a leading dot is not one).
// ponytail: counts chars, but the field selects by grapheme; a stem with a combining mark or
// an emoji sequence selects a little past its end. Count graphemes with unicode-segmentation
// (already in the tree through iced's text stack) when a real name shows it.
pub(super) fn stem_chars(name: &str) -> usize {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].chars().count(),
        _ => name.chars().count(),
    }
}

impl Viewer {
    fn shown_name(&self) -> Option<String> {
        Some(self.current()?.file_name()?.to_string_lossy().into_owned())
    }

    /// F2: the field opens on the shown photo's name.
    pub(super) fn begin_rename(&mut self) -> Task<Msg> {
        if self.at_work() || self.edits.renaming.is_some() {
            return Task::none();
        }
        let Some(text) = self.shown_name() else {
            return Task::none();
        };
        let stem = stem_chars(&text);
        self.edits.renaming = Some(Renaming {
            text,
            refused: None,
        });
        // (the field is in the chrome: asking for it leaves zen, as the info panel does)
        self.zen = false;
        self.chrome = true;
        self.menu = false;
        Task::batch([
            operation::focus(FIELD_ID),
            operation::select_range(FIELD_ID, 0, stem),
        ])
    }

    pub(super) fn edit_name(&mut self, text: String) {
        if let Some(r) = self.edits.renaming.as_mut() {
            *r = Renaming {
                text,
                refused: None,
            };
        }
    }

    /// Enter: the same name closes the field; a name the OS refuses says why; else the rename
    /// runs on a thread of its own and the field closes when it is done.
    pub(super) fn commit_rename(&mut self) -> Task<Msg> {
        if self.at_work() {
            return Task::none();
        }
        let (path, was) = (self.current().cloned(), self.shown_name());
        let (Some(r), Some(path), Some(was)) = (self.edits.renaming.as_mut(), path, was) else {
            return Task::none();
        };
        if r.text == was {
            self.edits.renaming = None;
            return Task::none();
        }
        if let Err(why) = names::check(&r.text, Rules::here()) {
            r.refused = Some(Failure::Name(why));
            return Task::none();
        }
        let name = r.text.clone();
        self.spawn(None, move || jobs::rename(path, name, false))
    }

    /// The rename answered. Renamed: the Viewer, its decoded picture and the library follow the
    /// new path (the same photo, no new decode) and Undo can rename it back. Not renamed: the
    /// field stays with the reason (an Undo's failure is a note).
    pub(super) fn renamed(
        &mut self,
        from: PathBuf,
        result: Result<PathBuf, Failure>,
        undo: bool,
        fx: &mut Effects,
    ) -> Task<Msg> {
        let to = match result {
            Ok(to) => to,
            Err(why) => {
                match self.edits.renaming.as_mut() {
                    Some(r) if !undo => r.refused = Some(why),
                    _ => self.failed(Op::Restore, why),
                }
                return Task::none();
            }
        };
        fx.changed.push(Change::Renamed {
            from: from.clone(),
            to: to.clone(),
        });
        if let Some(at) = self.files.iter().position(|p| *p == from) {
            self.files[at] = to.clone();
        }
        if let Some(mut slot) = self.images.remove(&from) {
            slot.cancel();
            let bytes = slot.bytes();
            self.images.insert(to.clone(), slot, bytes);
        }
        if let Some(turn) = self.turns.remove(&from) {
            self.turns.insert(to.clone(), turn);
        }
        self.turns_follow(&from, Some(&to));
        // Review item 15 & round-2 item 2: keep active animation and flip intact across rename
        // without stalling an in-flight decode batch.
        self.anim_on_rename(&from, to.clone());
        if !undo {
            self.edits.renaming = None;
            self.edits
                .undo
                .push(Entry::Renamed { from, to }, Instant::now());
        }
        self.want()
    }
}
