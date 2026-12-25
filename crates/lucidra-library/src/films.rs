// SPDX-License-Identifier: GPL-3.0-or-later
//! Which videos are films or a series' episodes (docs/specs/films.md). A server says so itself; for a file here only
//! strong signs count, all of them on this computer: the user's word, a folder marked as films, a name nobody gives
//! a clip of their own, the notes a film collection keeps beside a film. Not sure: it is a video like another.
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use lucidra_media::image::natural;
use rusqlite::Connection;

use crate::catalog::Catalog;
use crate::kind::Kind;
use crate::{ident, pathbytes};

/// A film, or an episode of a series.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Film {
    /// Its item (an index into [`Catalog::items`]).
    pub item: u32,
    /// The film's name, or the series'.
    pub title: Box<str>,
    /// The year (0: none).
    pub year: u16,
    pub episode: Option<(u16, u16)>,
    /// The episode's own name.
    pub name: Option<Box<str>>,
    /// The picture beside it (an index into [`Catalog::items`]).
    pub poster: Option<u32>,
    /// It was watched to its end.
    pub seen: bool,
}

/// What a file's name says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Named {
    pub title: String,
    pub year: u16,
    pub episode: Option<(u16, u16)>,
    pub name: Option<String>,
    /// The name alone says it is a film: an episode's number, or a year with the marks of a release.
    pub sure: bool,
    /// A name and a year in brackets, "The Long Coast (2024)": a film if it is as long as one.
    pub likely: bool,
}

/// A video named `Title (2024)` is a film from this length on (ms).
const FILM_MS: u32 = 40 * 60 * 1000;
/// A sample or a trailer beside a film is at most this long (ms).
const EXTRA_MS: u32 = 10 * 60 * 1000;

/// The words a release's name has after its year.
const MARKS: &[&str] = &[
    "2160p", "1080p", "1080i", "720p", "576p", "480p", "4k", "uhd", "bluray", "blu-ray", "bdrip",
    "brrip", "dvdrip", "webrip", "web-dl", "webdl", "hdtv", "hdrip", "remux", "x264", "x265",
    "h264", "h265", "hevc", "xvid",
];

/// How cameras, phones and recorders begin a name: never a film's.
const CLIPS: &[&str] = &[
    "img_",
    "img-",
    "vid_",
    "vid-",
    "vid2",
    "mvi_",
    "dsc",
    "dji_",
    "gopr",
    "gh0",
    "gx0",
    "pxl_",
    "mov_",
    "movi",
    "whatsapp",
    "screen",
    "recording",
    "signal-",
    "video_",
    "video-",
    "snapchat",
    "telegram",
    "trim.",
    "bandicam",
];

/// The parts of a name, and where each ends in it.
fn words(stem: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let apart = |c: char| c.is_whitespace() || matches!(c, '.' | '_' | '(' | ')' | '[' | ']' | ',');
    let mut from = 0;
    for (i, c) in stem.char_indices().chain([(stem.len(), ' ')]) {
        if apart(c) {
            if i > from {
                out.push((from, &stem[from..i]));
            }
            from = i + c.len_utf8();
        }
    }
    out
}

fn year(word: &str) -> Option<u16> {
    let y = word.parse().ok().filter(|_| word.len() == 4)?;
    (1900..=2100).contains(&y).then_some(y)
}

/// `S01E04`, `s1e4`, `1x04`: the season, the episode, and how much of `word` it is.
fn episode(word: &str) -> Option<(u16, u16)> {
    let digits = |s: &str, most: usize| -> Option<(u16, usize)> {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        (1..=most).contains(&n).then_some(())?;
        Some((s[..n].parse().ok()?, n))
    };
    let w = word.to_ascii_lowercase();
    if let Some(rest) = w.strip_prefix('s') {
        let (season, n) = digits(rest, 2)?;
        let rest = rest[n..].strip_prefix('e')?;
        let (ep, n) = digits(rest, 3)?;
        // (S01E04E05, S01E04-05: two episodes in one file, told as its first)
        let more = &rest[n..];
        let fine = more.is_empty() || more.starts_with(['e', '-']);
        return fine.then_some((season, ep));
    }
    let (season, n) = digits(&w, 2)?;
    let rest = w[n..].strip_prefix('x')?;
    // (two digits and nothing after: 1920x1080 and 16x9 are no episodes)
    (rest.len() == 2).then_some(())?;
    Some((season, digits(rest, 2)?.0))
}

/// Words with their dots and lines as spaces.
fn tidy(s: &str) -> String {
    let apart = |c: char| c == '.' || c == '_' || c.is_whitespace();
    let words: Vec<&str> = s.split(apart).filter(|w| !w.is_empty()).collect();
    let words = words.join(" ");
    words
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '(' | '[' | ']' | '–'))
        .to_string()
}

fn is_mark(word: &str) -> bool {
    let w = word.to_ascii_lowercase();
    MARKS
        .iter()
        .any(|m| w == *m || w.strip_prefix(m).is_some_and(|r| r.starts_with('-')))
}

/// Reads a video's name (without its extension).
pub fn read(stem: &str) -> Named {
    let words = words(stem);
    let lower = stem.to_lowercase();
    let clip = CLIPS.iter().any(|c| lower.starts_with(c));
    let whole = |sure| Named {
        title: tidy(stem),
        sure,
        ..Named::default()
    };
    if clip {
        return whole(false);
    }
    let mark = words.iter().position(|(_, w)| is_mark(w));
    if let Some(i) = words.iter().position(|(_, w)| episode(w).is_some()) {
        let (at, word) = words[i];
        let end = words[i + 1..]
            .iter()
            .find(|(_, w)| is_mark(w))
            .map_or(stem.len(), |w| w.0);
        let name = tidy(&stem[at + word.len()..end]);
        let before = tidy(&stem[..at]);
        // (a year after a series' name tells two of one name apart: it stays in the title)
        return Named {
            title: before,
            episode: episode(word),
            name: Some(name).filter(|n| !n.is_empty()),
            sure: true,
            ..Named::default()
        };
    }
    // (the last year before the marks, and not the first word: "2012 (2009)", "1917 (2019)")
    let until = mark.unwrap_or(words.len());
    let mut years = (1..until).rev().filter(|&i| year(words[i].1).is_some());
    let Some(i) = years.next() else {
        return Named {
            title: tidy(&stem[..mark.map_or(stem.len(), |m| words[m].0)]),
            ..whole(false)
        };
    };
    let (at, word) = words[i];
    let title = tidy(&stem[..at]);
    let bracketed = stem[..at].ends_with('(') && stem[at + word.len()..].starts_with(')');
    Named {
        // (figures alone are a date before they are a film)
        sure: mark.is_some() && title.chars().any(char::is_alphabetic)
            || mark.is_some() && bracketed,
        likely: bracketed && !title.is_empty(),
        title,
        year: year(word).unwrap_or(0),
        ..Named::default()
    }
}

/// `Season 1`, `S01`, `Staffel 2`: a folder of one season.
fn season(folder: &str) -> Option<u16> {
    let f = folder.trim().to_lowercase();
    if f == "specials" {
        return Some(0);
    }
    let names = [
        "season",
        "staffel",
        "saison",
        "temporada",
        "stagione",
        "sezon",
        "musim",
        "الموسم",
        "series",
        "s",
    ];
    let rest = names.iter().find_map(|n| f.strip_prefix(n))?;
    rest.trim_matches([' ', '.', '_', '-'])
        .parse()
        .ok()
        .filter(|n| *n < 100)
}

/// The pictures a collection keeps beside a film named `stem`: its poster, or another that is no photo of the user's.
fn beside(picture: &str, stem: &str) -> Option<bool> {
    let p = picture.to_lowercase();
    let stem = stem.to_lowercase();
    let own = p
        .strip_prefix(&stem)
        .map(|r| r.trim_start_matches(['-', '.', '_', ' ']));
    let poster = ["poster", "cover", "folder", "movie", "front"];
    let other = [
        "fanart",
        "backdrop",
        "background",
        "banner",
        "landscape",
        "clearart",
        "clearlogo",
        "logo",
        "disc",
        "thumb",
    ];
    let season = p.starts_with("season") && p.ends_with("-poster");
    match own {
        Some("") => Some(true),
        _ if poster.contains(&&*p) || own.is_some_and(|o| poster.contains(&o)) => Some(true),
        _ if season || other.contains(&&*p) || own.is_some_and(|o| other.contains(&o)) => {
            Some(false)
        }
        _ => None,
    }
}

/// What the user and the disk said of films.
struct Told {
    /// Items (their permanent ids) the user called a film, or not one.
    said: HashMap<ident::Id, bool>,
    seen: HashSet<ident::Id>,
    folders: Vec<PathBuf>,
    /// Paths without their extension that have a film's note (`.nfo`) beside them, by root.
    notes: HashMap<i64, HashSet<PathBuf>>,
}

fn told(conn: &Connection) -> rusqlite::Result<Told> {
    let mut t = Told {
        said: HashMap::new(),
        seen: HashSet::new(),
        folders: Vec::new(),
        notes: HashMap::new(),
    };
    let mut st = conn.prepare("SELECT asset_id, film, seen FROM film_words")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let Some(id) = ident::parse(r.get_ref(0)?.as_str()?) else {
            continue;
        };
        if let Some(film) = r.get::<_, Option<bool>>(1)? {
            t.said.insert(id, film);
        }
        if r.get(2)? {
            t.seen.insert(id);
        }
    }
    let mut st = conn.prepare("SELECT path FROM film_folders")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        t.folders
            .push(pathbytes::from_bytes(r.get_ref(0)?.as_blob()?));
    }
    let mut st = conn.prepare("SELECT root_id, stem FROM film_notes")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let stem = pathbytes::from_bytes(r.get_ref(1)?.as_blob()?);
        t.notes.entry(r.get(0)?).or_default().insert(stem);
    }
    Ok(t)
}

/// A folder's names from the nearest up, and whether it is in one marked as films.
struct Place {
    names: [String; 2],
    marked: bool,
    noted: bool,
}

/// Finds the films of `cat`, and takes them and the pictures beside them out of its Timeline.
pub(crate) fn find(conn: &Connection, cat: &mut Catalog) -> rusqlite::Result<()> {
    let told = told(conn)?;
    cat.film_folders.clone_from(&told.folders);
    let mut places: HashMap<u32, Place> = HashMap::new();
    let mut films: Vec<Film> = Vec::new();
    for (it, i) in cat.items.iter().zip(0u32..) {
        if it.kind != Kind::Video {
            continue;
        }
        let id = cat.item_id(i);
        let said = told.said.get(&id).copied();
        let here = !cat.is_remote(i);
        if said == Some(false) || (said.is_none() && !here) {
            continue;
        }
        let name = it.name.to_string_lossy();
        let stem = Path::new(&*name)
            .file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let place = places
            .entry(it.dir)
            .or_insert_with(|| place(cat, &told, it.dir));
        let noted = place.noted || noted(cat, &told, it.dir, Path::new(OsStr::new(&*stem)));
        let n = read(&stem);
        let long = it.duration_ms >= FILM_MS;
        let lower = stem.to_lowercase();
        let extra =
            ["sample", "trailer"].iter().any(|w| lower.contains(w)) && it.duration_ms < EXTRA_MS;
        let film = place.marked || n.sure || noted || (n.likely && long);
        if said.is_none() && (extra || !film) {
            continue;
        }
        films.push(named(i, n, place, &stem, told.seen.contains(&id)));
    }
    if films.is_empty() {
        return Ok(());
    }
    let mut out: HashSet<u32> = films.iter().map(|f| f.item).collect();
    pictures(cat, &mut films, &mut out);
    cat.timeline.retain(|i| !out.contains(i));
    films.sort_by_cached_key(|f| {
        (
            natural::key(&f.title.to_lowercase()),
            f.year,
            f.episode,
            f.item,
        )
    });
    cat.films = films;
    Ok(())
}

fn place(cat: &Catalog, told: &Told, dir: u32) -> Place {
    let path = cat.dir_path(dir).unwrap_or_default();
    let mut up = path.iter().rev().map(|n| n.to_string_lossy().into_owned());
    Place {
        names: [up.next().unwrap_or_default(), up.next().unwrap_or_default()],
        marked: told.folders.iter().any(|f| path.starts_with(f)),
        noted: noted(cat, told, dir, Path::new("movie")),
    }
}

fn noted(cat: &Catalog, told: &Told, dir: u32, stem: &Path) -> bool {
    let Some(root) = cat.roots.get(cat.dirs[dir as usize].root as usize) else {
        return false;
    };
    // (no path is made where no film has a note)
    let Some(notes) = told.notes.get(&root.id) else {
        return false;
    };
    let path = cat.dir_path(dir).unwrap_or_default();
    path.strip_prefix(&root.path)
        .is_ok_and(|rel| notes.contains(&rel.join(stem)))
}

fn named(item: u32, n: Named, place: &Place, stem: &str, seen: bool) -> Film {
    let [near, above] = &place.names;
    let in_season = season(near);
    let series = || tidy(if in_season.is_some() { above } else { near });
    let mut f = Film {
        item,
        year: n.year,
        episode: n.episode,
        name: n.name.map(Into::into),
        title: n.title.clone().into(),
        seen,
        ..Film::default()
    };
    // "Night Shift/Season 1/03 - The Door.mkv": the folder has the season, the name its number
    let number: String = stem.chars().take_while(char::is_ascii_digit).collect();
    if let (None, Some(s), Ok(e)) = (f.episode, in_season, number.parse::<u16>())
        && e < 1000
    {
        f.episode = Some((s, e));
        let name = tidy(&stem[number.len()..]);
        f.name = Some(name).filter(|n| !n.is_empty()).map(Into::into);
        f.title = "".into();
    }
    if f.episode.is_some() && (f.title.is_empty() || in_season.is_some()) {
        f.title = series().into();
    }
    if f.title.is_empty() {
        f.title = stem.into();
    }
    f
}

/// Gives each film the picture beside it; those pictures are no photos of the Timeline's.
fn pictures(cat: &Catalog, films: &mut [Film], out: &mut HashSet<u32>) {
    let dirs: HashSet<u32> = films
        .iter()
        .map(|f| cat.items[f.item as usize].dir)
        .collect();
    let stem = |i: u32| {
        let name = Path::new(&*cat.items[i as usize].name);
        name.file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned())
    };
    let mut near: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
    for d in &dirs {
        let items = cat.dirs[*d as usize].items.iter().copied();
        let images = items.filter(|&i| cat.items[i as usize].kind == Kind::Image);
        near.insert(*d, images.map(|i| (i, stem(i))).collect());
    }
    for f in films {
        let dir = cat.items[f.item as usize].dir;
        let own = stem(f.item);
        let mut best = None;
        for (i, name) in &near[&dir] {
            let Some(poster) = beside(name, &own) else {
                continue;
            };
            out.insert(*i);
            // (its own before the folder's)
            let mine = name.to_lowercase().starts_with(&own.to_lowercase());
            if poster && (best.is_none() || mine) {
                best = Some(*i);
            }
        }
        // (a season's folder: the series' poster is in the one above)
        let above = cat.dirs[dir as usize]
            .parent
            .filter(|_| best.is_none() && f.episode.is_some());
        if let Some(up) = above {
            let mut items = cat.dirs[up as usize].items.iter().copied();
            best = items.find(|&i| {
                cat.items[i as usize].kind == Kind::Image && beside(&stem(i), "\0") == Some(true)
            });
            out.extend(best);
        }
        f.poster = best;
    }
}

#[cfg(test)]
#[path = "films_tests.rs"]
mod tests;
