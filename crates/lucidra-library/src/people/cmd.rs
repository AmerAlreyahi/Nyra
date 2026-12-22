// SPDX-License-Identifier: GPL-3.0-or-later
//! What the People pages ask the library to do (docs/specs/people.md AC-PEOPLE-6..9): one command in,
//! one answer out, run on the writer thread. The answer carries the undo token the page keeps.
use rusqlite::Connection;

use super::cluster::PersonId;
use super::store::{
    self, MergeUndo, RejectUndo, merge_people, person_named, reject_photo, rename_person,
    set_cover_face, set_hidden, undo_merge, undo_reject,
};
use crate::db::Writer;

/// A People action.
#[derive(Debug, Clone, PartialEq)]
pub enum PeopleCmd {
    /// Name a person (empty: unnamed). Unless `same` says it is not the same person, a name that
    /// another person already has asks first ([`PeopleDone::SameName`]).
    Rename {
        id: i64,
        name: String,
        same: Option<bool>,
    },
    /// Merge `other` into `keep` (the page's person keeps its name, or takes the other's).
    Merge {
        keep: i64,
        other: i64,
    },
    UndoMerge(MergeUndo),
    Hide {
        id: i64,
        hidden: bool,
    },
    /// "Not this person": the faces of `person` in the photos `assets` (their permanent ids).
    NotThisPerson {
        person: i64,
        assets: Vec<String>,
    },
    UndoReject(Vec<RejectUndo>),
    /// "Use as <name>'s photo".
    UseAsPhoto {
        person: i64,
        asset: String,
    },
}

/// What happened.
#[derive(Debug, Clone, PartialEq)]
pub enum PeopleDone {
    Renamed {
        id: i64,
    },
    /// Another person has this name: "Same person?" (Yes merges `id` into `other`, No names anyway).
    SameName {
        id: i64,
        name: String,
        other: i64,
    },
    Merged {
        keep: i64,
        other_name: Option<String>,
        undo: MergeUndo,
    },
    Hidden {
        id: i64,
        hidden: bool,
    },
    Rejected {
        person: i64,
        undo: Vec<RejectUndo>,
    },
    Cover {
        person: i64,
    },
    /// An undo was applied (or its target had moved on: nothing changed).
    Undone,
    /// Nothing changed (the person or photo is gone).
    Nothing,
}

fn name_of(conn: &Connection, id: PersonId) -> Option<String> {
    store::person_name(conn, id).ok().flatten().flatten()
}

/// Runs `c`.
pub fn run(w: &mut Writer, c: PeopleCmd) -> rusqlite::Result<PeopleDone> {
    Ok(match c {
        PeopleCmd::Rename { id, name, same } => {
            let pid = PersonId(id);
            let clean = store::normalize_name(Some(&name));
            if let (Some(n), None) = (&clean, same)
                && let Some((other, _)) = person_named(w.conn(), n, pid)?
            {
                return Ok(PeopleDone::SameName {
                    id,
                    name: n.clone(),
                    other: other.0,
                });
            }
            match same {
                // "Same person?" Yes: the person becomes the other one (their name stays)
                Some(true) => {
                    let Some(n) = &clean else {
                        return Ok(PeopleDone::Nothing);
                    };
                    let Some((other, _)) = person_named(w.conn(), n, pid)? else {
                        return Ok(PeopleDone::Nothing);
                    };
                    let other_name = name_of(w.conn(), pid);
                    match merge_people(w, other, pid)? {
                        Some(undo) => PeopleDone::Merged {
                            keep: other.0,
                            other_name,
                            undo,
                        },
                        None => PeopleDone::Nothing,
                    }
                }
                _ => match rename_person(w, pid, Some(&name))? {
                    true => PeopleDone::Renamed { id },
                    false => PeopleDone::Nothing,
                },
            }
        }
        PeopleCmd::Merge { keep, other } => {
            let other_name = name_of(w.conn(), PersonId(other));
            match merge_people(w, PersonId(keep), PersonId(other))? {
                Some(undo) => PeopleDone::Merged {
                    keep,
                    other_name,
                    undo,
                },
                None => PeopleDone::Nothing,
            }
        }
        PeopleCmd::UndoMerge(u) => {
            undo_merge(w, &u)?;
            PeopleDone::Undone
        }
        PeopleCmd::Hide { id, hidden } => match set_hidden(w, PersonId(id), hidden)? {
            true => PeopleDone::Hidden { id, hidden },
            false => PeopleDone::Nothing,
        },
        PeopleCmd::NotThisPerson { person, assets } => {
            let mut undo = Vec::new();
            for asset in &assets {
                undo.extend(reject_photo(w, PersonId(person), asset)?);
            }
            match undo.is_empty() {
                false => PeopleDone::Rejected { person, undo },
                true => PeopleDone::Nothing,
            }
        }
        PeopleCmd::UndoReject(u) => {
            // (newest first: the cover the first rejection cleared comes back)
            for one in u.iter().rev() {
                undo_reject(w, one)?;
            }
            PeopleDone::Undone
        }
        PeopleCmd::UseAsPhoto { person, asset } => {
            match set_cover_face(w, PersonId(person), &asset)? {
                Some(_) => PeopleDone::Cover { person },
                None => PeopleDone::Nothing,
            }
        }
    })
}

#[cfg(test)]
#[path = "cmd_tests.rs"]
mod tests;
