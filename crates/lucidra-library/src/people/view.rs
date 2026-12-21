// SPDX-License-Identifier: GPL-3.0-or-later
//! What the People pages read (docs/specs/people.md AC-PEOPLE-4, 5): the list with each person's
//! round picture, and one person's photos. Read-only, on a reader connection, for a thread that
//! is not the UI's. Pictures come from the cached thumbnails only, never an original.
use std::path::Path;

use lucidra_media::image::{Rgba, thumb};
use rusqlite::{Connection, OptionalExtension, params};

use super::cluster::PersonId;
use super::store::{list_people, person_photos};
use crate::ident::{self, Id};
use crate::thumbs;

/// A round picture's side in px (the grid draws it at 112 and a person's page at 72).
pub const COVER_PX: u32 = 112;
/// The people whose picture is made in one load; the others show their first letter until a
/// later load (a person's picture is one cached file read).
// ponytail: the first 200 people get a picture; load the rest as the grid scrolls to them.
pub const COVER_MAX: usize = 200;

/// One person of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: i64,
    pub name: Option<String>,
    pub photos: usize,
}

/// The People page's data.
#[derive(Debug, Default)]
pub struct PeopleList {
    pub hidden: bool,
    pub people: Vec<Person>,
    /// How many people are hidden (the "Hidden (N)" link).
    pub hidden_n: usize,
    /// The people shown, as the sidebar counts them (formatted once per load).
    pub count: String,
    /// Each picture, by person id.
    pub covers: Vec<(i64, Rgba)>,
}

/// One person's page: who, how many photos, which years, and the items (permanent ids).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonPage {
    pub id: i64,
    pub name: Option<String>,
    pub photos: usize,
    pub taken: Option<(i64, i64)>,
    pub items: Vec<Id>,
}

/// The list of people (`hidden`: the hidden ones) with the pictures of the first [`COVER_MAX`].
pub fn load_list(conn: &Connection, cache: &Path, hidden: bool) -> rusqlite::Result<PeopleList> {
    let rows = list_people(conn, hidden)?;
    let hidden_n = if hidden {
        rows.len()
    } else {
        list_people(conn, true)?.len()
    };
    let mut covers = Vec::new();
    for p in rows.iter().take(COVER_MAX) {
        if let Some(face) = p.cover_face
            && let Some(c) = cover(conn, cache, face.0)?
        {
            covers.push((p.id.0, c));
        }
    }
    let count = rows.len().to_string();
    Ok(PeopleList {
        hidden,
        count,
        people: rows
            .into_iter()
            .map(|p| Person {
                id: p.id.0,
                name: p.name,
                photos: p.photo_count,
            })
            .collect(),
        hidden_n,
        covers,
    })
}

/// The picture of face `face`: its box cut from the item's cached 320 thumbnail.
fn cover(conn: &Connection, cache: &Path, face: i64) -> rusqlite::Result<Option<Rgba>> {
    let found: Option<(String, f64, f64, f64, f64)> = conn
        .query_row(
            "SELECT coalesce(a.content_id, a.id), f.x, f.y, f.w, f.h \
             FROM faces f JOIN assets a ON a.id = f.asset_id WHERE f.id = ?1",
            params![face],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    let Some((content, x, y, w, h)) = found else {
        return Ok(None);
    };
    let Some(id) = ident::parse(&content) else {
        return Ok(None);
    };
    let Ok(bytes) = std::fs::read(thumbs::file(cache, &id)) else {
        return Ok(None);
    };
    let Ok(img) = thumb::decode_cached(&bytes) else {
        return Ok(None);
    };
    Ok(lucidra_media::cover::face_from_thumb(
        &img,
        [x as f32, y as f32, w as f32, h as f32],
        COVER_PX,
    ))
}

/// One person's page (`None`: no such person, or merged away).
pub fn load_person(conn: &Connection, id: i64) -> rusqlite::Result<Option<PersonPage>> {
    let name: Option<Option<String>> = conn
        .query_row(
            "SELECT name FROM people WHERE id = ?1 AND merged_into IS NULL",
            params![id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(name) = name else { return Ok(None) };
    let p = person_photos(conn, PersonId(id))?;
    Ok(Some(PersonPage {
        id,
        name,
        photos: p.item_ids.len(),
        taken: p.min_taken_at.zip(p.max_taken_at),
        items: p.item_ids,
    }))
}
