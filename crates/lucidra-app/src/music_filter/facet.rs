// SPDX-License-Identifier: GPL-3.0-or-later
//! A chip's checklist (AC-MF-1): every value of one field with the number of songs that have it
//! under the *other* filters ("counts reflect the other active filters"), so ticking Artist
//! shows the albums of those artists only.
use std::collections::{HashMap, HashSet};

use lucidra_library::Catalog;

use super::matching::{Compiled, dir_label, format_of};
use super::{Field, Filter};

/// One field's values and counts, by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Facet {
    pub field: Field,
    /// (value, songs), sorted by name ignoring case; years newest first. A song without the
    /// tag is in no row.
    pub rows: Vec<(Box<str>, u32)>,
}

pub fn facet(f: &Filter, cat: &Catalog, field: Field) -> Facet {
    let c = Compiled::new(&f.without(field), cat);
    let mut by_text: HashMap<&str, u32> = HashMap::new();
    let mut by_year: HashMap<u16, u32> = HashMap::new();
    let mut by_dir: HashMap<u32, u32> = HashMap::new();
    let mut by_format: HashMap<String, u32> = HashMap::new();
    for s in cat.songs.iter().filter(|s| c.passes(cat, s)) {
        let it = &cat.items[s.item as usize];
        match field {
            Field::Artist => by_text_add(&mut by_text, s.artist.as_deref()),
            Field::Album => by_text_add(&mut by_text, s.album.as_deref()),
            Field::Genre => by_text_add(&mut by_text, s.genre.as_deref()),
            Field::Year if s.year != 0 => *by_year.entry(s.year).or_default() += 1,
            Field::Folder => *by_dir.entry(it.dir).or_default() += 1,
            Field::Format => {
                if let Some(e) = format_of(&it.name) {
                    *by_format.entry(e.to_ascii_uppercase()).or_default() += 1;
                }
            }
            Field::Year | Field::Playlist => {}
        }
    }
    let mut rows: Vec<(Box<str>, u32)> = match field {
        Field::Playlist => {
            // (playlists of the same name are one row; a song in both counts once)
            let mut by_name: HashMap<String, (&str, HashSet<u32>)> = HashMap::new();
            for p in &cat.playlists {
                let songs = p.songs.iter().copied();
                let songs = songs.filter(|&i| c.passes(cat, &cat.songs[i as usize]));
                let row = by_name.entry(p.name.to_lowercase());
                let row = row.or_insert_with(|| (&p.name, HashSet::new()));
                row.1.extend(songs);
            }
            (by_name.into_values())
                .filter(|(_, songs)| !songs.is_empty())
                .map(|(name, songs)| (name.into(), songs.len() as u32))
                .collect()
        }
        Field::Year => by_year
            .into_iter()
            .map(|(y, n)| (y.to_string().into(), n))
            .collect(),
        Field::Folder => {
            // (folders of the same label are one row)
            let mut by_label: HashMap<String, u32> = HashMap::new();
            for (d, n) in by_dir {
                *by_label.entry(dir_label(cat, d)).or_default() += n;
            }
            by_label.into_iter().map(|(l, n)| (l.into(), n)).collect()
        }
        Field::Format => by_format.into_iter().map(|(e, n)| (e.into(), n)).collect(),
        _ => by_text.into_iter().map(|(t, n)| (t.into(), n)).collect(),
    };
    match field {
        // (numbers: 2024 before 1999; as numbers, not as text)
        Field::Year => rows.sort_unstable_by(|a, b| b.0.len().cmp(&a.0.len()).then(b.0.cmp(&a.0))),
        _ => rows.sort_by_cached_key(|(t, _)| (t.to_lowercase(), t.clone())),
    }
    Facet { field, rows }
}

fn by_text_add<'a>(map: &mut HashMap<&'a str, u32>, value: Option<&'a str>) {
    if let Some(v) = value {
        *map.entry(v).or_default() += 1;
    }
}
