// SPDX-License-Identifier: GPL-3.0-or-later
//! The catalog as the views see it (AC-LIB-10, AC-LIB-11): every item in memory in a compact form
//! (≈ 70 B + its name), its folder tree, and the Timeline order — loaded by one query on a reader
//! thread and handed to the UI as an `Arc` (the UI never queries SQLite). Paths are rebuilt from
//! the folder tree (a name per item, a name per folder), not stored whole.
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use lucidra_core::remote;
use rusqlite::Connection;

use crate::db::{self, Root};
use crate::ident::{self, Id};
use crate::kind::Kind;
use crate::pathbytes;
use lucidra_media::image::natural;

/// One indexed file.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The id of its bytes as they are now (the content id): what thumbnails, seek previews and
    /// searches key on, so an edit makes a fresh thumbnail. The item's permanent id, which the
    /// user's data hangs off, is [`Catalog::item_id`].
    pub id: Id,
    pub kind: Kind,
    /// Its folder (an index into [`Catalog::dirs`]).
    pub dir: u32,
    pub name: Box<OsStr>,
    pub size: u64,
    /// The shown size (0 × 0 when unknown).
    pub width: u32,
    pub height: u32,
    /// When it was taken (wall-clock seconds from EXIF), else its modified time (UTC seconds).
    pub date: i64,
    /// When the file was last changed (UTC seconds).
    pub modified: i64,
    pub duration_ms: u32,
    /// Marked as a favourite (AC-FAV-1); stored on the asset, so it survives a rename or a move.
    pub favorite: bool,
    /// This path's own key: a hash of its root and path, so two copies of one asset (one `id`)
    /// differ (a selection is keyed `(id, file)`, AC-SEL-1). Stable within a session only.
    pub file: u64,
}

impl Item {
    /// Width over height (1 when the size is unknown: a square tile).
    pub fn aspect(&self) -> f32 {
        match (self.width, self.height) {
            (w, h) if w > 0 && h > 0 => w as f32 / h as f32,
            _ => 1.0,
        }
    }
}

/// A folder: a root's own folder (no parent) or one inside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Dir {
    /// The root (an index into [`Catalog::roots`]).
    pub root: u32,
    pub parent: Option<u32>,
    /// Its name (a root's folder: empty).
    pub name: OsString,
    /// Subfolders, newest first (their newest item), then by name.
    pub children: Vec<u32>,
    /// Its own items, newest first.
    pub items: Vec<u32>,
    /// Items in it and below.
    pub total: u32,
    /// Bytes of its own items.
    pub bytes: u64,
}

/// A song's tags (the Music page's All songs; audio items only, so photos cost nothing).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Song {
    /// Its item (an index into [`Catalog::items`]).
    pub item: u32,
    pub title: Option<Box<str>>,
    pub artist: Option<Box<str>>,
    pub album: Option<Box<str>>,
    pub genre: Option<Box<str>>,
    /// The year (0: none).
    pub year: u16,
    /// The disc number (0: none).
    pub disc: u32,
    /// The track number (0: none).
    pub track: u32,
}

/// A server's playlist: its songs that are in the catalog, each once, in its order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Playlist {
    pub name: Box<str>,
    /// Indexes into [`Catalog::songs`].
    pub songs: Vec<u32>,
}

/// Everything the views draw.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    pub roots: Vec<Root>,
    /// Per root: its folder (an index into `dirs`).
    pub root_dirs: Vec<u32>,
    pub dirs: Vec<Dir>,
    pub items: Vec<Item>,
    /// Photos and videos, newest first (the Timeline).
    pub timeline: Vec<u32>,
    pub images: u32,
    pub videos: u32,
    pub audio: u32,
    /// The songs: by artist, album, track, then title (natural order, case ignored; a song
    /// without an artist after those with one).
    pub songs: Vec<Song>,
    /// By name (docs/specs/music-servers.md, AC-SUB-6).
    pub playlists: Vec<Playlist>,
    /// The permanent item id of the items whose bytes have changed since they were first indexed
    /// (their content id, [`Item::id`], is not it): by index into `items`. Sparse: an item that
    /// was never edited has one id, so a library of 100k costs no second id per item (ADR 0024 §9).
    pub item_ids: HashMap<u32, Id>,
    /// Bytes by kind and by root, summed as the catalog is built (the Storage card).
    pub sizes: Sizes,
    /// Films and episodes (docs/specs/films.md): by title, then the season and the episode. They are not in
    /// `timeline`, nor are the pictures beside them.
    pub films: Vec<crate::films::Film>,
    /// The folders the user marked as films.
    pub film_folders: Vec<PathBuf>,
    /// Files here that are on a server too, which shows them once: the item, the server's root (an index into
    /// [`Catalog::roots`]). In order.
    pub both: Vec<(u32, u32)>,
    /// The pixels each item really holds, by index into `items` (docs/specs/sorting.md,
    /// AC-SO-11): 0 is not measured (yet), or nothing to measure it by. Empty: nobody asked
    /// ([`crate::Cmd::Measure`]).
    pub held: Vec<u32>,
    /// Filled as the catalog is read, away from the window's thread: [`Catalog::name_ranks`].
    pub by_name: OnceLock<Vec<u32>>,
}

/// What the library weighs: bytes by kind (photos, videos, music) and by root (an index into
/// [`Catalog::roots`]). Missing items are not in the catalog, so they are not counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sizes {
    pub by_kind: [u64; 3],
    pub by_root: Vec<u64>,
}

impl Sizes {
    /// The slot of `kind` in `by_kind`.
    pub fn slot(kind: Kind) -> usize {
        match kind {
            Kind::Image => 0,
            Kind::Video => 1,
            Kind::Audio => 2,
        }
    }

    /// Every byte of the library.
    pub fn total(&self) -> u64 {
        self.by_kind.iter().sum()
    }
}

impl Catalog {
    /// [`ranks_of`] the items' names, by index into `items`.
    pub fn name_ranks(&self) -> &[u32] {
        self.by_name
            .get_or_init(|| ranks_of(self.items.iter().map(|i| &*i.name)))
    }

    /// The permanent id of `item` (what favourites, albums and tags are keyed by).
    pub fn item_id(&self, item: u32) -> Id {
        self.item_ids
            .get(&item)
            .copied()
            .unwrap_or_else(|| self.items[item as usize].id)
    }

    /// `item` is on a server, not on this computer.
    pub fn is_remote(&self, item: u32) -> bool {
        let dir = self.items.get(item as usize).map(|i| i.dir as usize);
        let root = dir.and_then(|d| self.dirs.get(d)).map(|d| d.root as usize);
        let root = root.and_then(|r| self.roots.get(r));
        root.is_some_and(|r| remote::is_remote(&r.path))
    }

    /// The root `item` is in (an index into [`Catalog::roots`]).
    pub fn root_at(&self, item: u32) -> Option<u32> {
        let dir = self.items.get(item as usize)?.dir;
        Some(self.dirs.get(dir as usize)?.root)
    }

    /// `item` is on the server whose root is `root`, whether or not its file is here too.
    pub fn is_on(&self, item: u32, root: u32) -> bool {
        self.root_at(item) == Some(root) || self.both.binary_search(&(item, root)).is_ok()
    }

    /// Notes which files here are on a server too (`pairs`: the file, the server's root).
    pub(crate) fn mark_both(&mut self, pairs: &[(PathBuf, u32)]) {
        let mut at: HashMap<u64, u32> = HashMap::with_capacity(pairs.len());
        for (path, root) in pairs {
            let here = self.roots.iter().filter(|r| !remote::is_remote(&r.path));
            let within = here.filter_map(|r| Some((r.id, path.strip_prefix(&r.path).ok()?)));
            for (id, rel) in within {
                at.insert(file_key(id, &pathbytes::to_bytes(rel)), *root);
            }
        }
        if !at.is_empty() {
            let items =
                (self.items.iter().zip(0..)).filter_map(|(it, i)| Some((i, *at.get(&it.file)?)));
            self.both.extend(items);
            self.both.sort_unstable();
        }
    }

    /// The full path of `item` (its root's path, its folders, its name).
    pub fn path(&self, item: u32) -> Option<PathBuf> {
        let it = self.items.get(item as usize)?;
        let mut path = self.dir_path(it.dir)?;
        // (a server's item has a folder of its own, left out of the tree: it is in the id)
        if remote::is_remote(&path) {
            path.push(remote::hex(it.id.last_chunk::<16>()?));
        }
        path.push(&*it.name);
        Some(path)
    }

    /// The full path of folder `dir`.
    pub fn dir_path(&self, dir: u32) -> Option<PathBuf> {
        let mut names = Vec::new();
        let mut at = self.dirs.get(dir as usize)?;
        while let Some(p) = at.parent {
            names.push(&at.name);
            at = self.dirs.get(p as usize)?;
        }
        let mut path = self.roots.get(at.root as usize)?.path.clone();
        path.extend(names.into_iter().rev());
        Some(path)
    }

    /// The folders from the root's down to `dir` (a breadcrumb).
    pub fn trail(&self, dir: u32) -> Vec<u32> {
        let mut out = vec![dir];
        let mut at = dir;
        while let Some(p) = self.dirs.get(at as usize).and_then(|d| d.parent) {
            out.push(p);
            at = p;
        }
        out.reverse();
        out
    }
}

/// Loads the catalog from `conn` (a reader) in one read transaction: its queries see one
/// snapshot (an item committed between two of them is never half in). Blocking: the reader
/// thread calls it.
/// The date a file is shown under (seconds): when it was taken, else its path's modified time.
/// The one definition: the Timeline's items use it, and [`DATE_SQL`] is the same in SQL (search's
/// `year:` / `date:`).
// ponytail: a file without EXIF is dated by its modified time in UTC (taken_at is wall
// clock); add the local offset (a zone lookup per platform) when day sections must match
// the user's calendar for such files.
pub fn item_date(taken: Option<i64>, mtime_s: i64) -> i64 {
    taken.unwrap_or(mtime_s)
}

/// [`item_date`] on `assets a` and its path rows (a file kept in two places: the earliest).
/// Stored in `assets.sort_date` by triggers (migration 10) so searches walk an index; the triggers
/// compute exactly this: `coalesce(taken_at, min(path mtime) / 1000, modified_at / 1000)`.
pub const DATE_SQL: &str = "a.sort_date";

pub fn load(conn: &Connection) -> rusqlite::Result<Catalog> {
    let tx = conn.unchecked_transaction()?;
    let cat = load_in(&tx)?;
    tx.commit()?;
    Ok(cat)
}

fn load_in(conn: &Connection) -> rusqlite::Result<Catalog> {
    // (a server whose items are not to show is left out, items and all)
    let off: Vec<i64> = conn
        .prepare("SELECT id FROM roots WHERE enabled = 0")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut roots = db::roots(conn)?;
    roots.retain(|r| !off.contains(&r.id));
    let root_index: HashMap<i64, u32> = roots
        .iter()
        .enumerate()
        .map(|(i, r)| (r.id, i as u32))
        .collect();
    let mut cat = Catalog {
        sizes: Sizes {
            by_kind: [0; 3],
            by_root: vec![0; roots.len()],
        },
        roots,
        ..Catalog::default()
    };
    for (i, _) in cat.roots.iter().enumerate() {
        cat.root_dirs.push(cat.dirs.len() as u32);
        cat.dirs.push(Dir {
            root: i as u32,
            parent: None,
            name: OsString::new(),
            children: Vec::new(),
            items: Vec::new(),
            total: 0,
            bytes: 0,
        });
    }
    let mut child: HashMap<(u32, OsString), u32> = HashMap::new();
    // two plain scans and a join in memory: SQLite's join walks the paths by asset and looks
    // every asset up by its text key (100k: ~370 ms); two table scans are ~70 ms each
    // (hidden: a server's item whose file is here too, AC-SYNC-3)
    let mut facts: HashMap<Id, Facts> = HashMap::new();
    {
        let mut st = conn.prepare(
            "SELECT id, kind, width, height, taken_at, duration_ms, favorite, content_id \
             FROM assets WHERE hidden = 0",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let (Some(id), Some(kind)) = (
                ident::parse(r.get_ref(0)?.as_str()?),
                Kind::of_str(r.get_ref(1)?.as_str()?),
            ) else {
                continue;
            };
            facts.insert(
                id,
                Facts {
                    tags: None,
                    kind,
                    width: r.get::<_, Option<u32>>(2)?.unwrap_or(0),
                    height: r.get::<_, Option<u32>>(3)?.unwrap_or(0),
                    taken: r.get(4)?,
                    duration_ms: r
                        .get::<_, Option<i64>>(5)?
                        .map_or(0, |d| d.clamp(0, i64::from(u32::MAX)) as u32),
                    favorite: r.get::<_, i64>(6)? != 0,
                    // (a row with no content id yet is its own)
                    content: r
                        .get_ref(7)?
                        .as_str_or_null()?
                        .and_then(ident::parse)
                        .unwrap_or(id),
                },
            );
        }
    }
    // the songs' tags: a second query on the (kind, taken_at) index, so a library of photos reads
    // no extra column (measured: the tags in the scan above cost +6 % on 10k photos)
    {
        let mut st = conn.prepare(
            "SELECT id, title, artist, album, track_no, disc_no, genre, year FROM assets WHERE kind = ?1",
        )?;
        let mut rows = st.query([Kind::Audio.as_str()])?;
        while let Some(r) = rows.next()? {
            let Some(id) = ident::parse(r.get_ref(0)?.as_str()?) else {
                continue;
            };
            let Some(f) = facts.get_mut(&id) else {
                continue;
            };
            let text = |i: usize| -> rusqlite::Result<Option<Box<str>>> {
                Ok(r.get::<_, Option<String>>(i)?
                    .filter(|t| !t.trim().is_empty())
                    .map(String::into_boxed_str))
            };
            f.tags = Some(Box::new(Song {
                item: 0,
                title: text(1)?,
                artist: text(2)?,
                album: text(3)?,
                track: r
                    .get::<_, Option<i64>>(4)?
                    .map_or(0, |t| t.clamp(0, 9999) as u32),
                disc: r
                    .get::<_, Option<i64>>(5)?
                    .map_or(0, |t| t.clamp(0, 9999) as u32),
                genre: text(6)?,
                year: r
                    .get::<_, Option<i64>>(7)?
                    .map_or(0, |y| y.clamp(0, 9999) as u16),
            }));
        }
    }
    // the paths in key order (root, path): a folder's files come together
    let mut st = conn.prepare(
        "SELECT root_id, rel_path, size, mtime, asset_id FROM asset_paths ORDER BY root_id, rel_path",
    )?;
    let mut rows = st.query([])?;
    let mut last: Option<(u32, PathBuf, u32)> = None;
    while let Some(r) = rows.next()? {
        let Some(&root) = root_index.get(&r.get::<_, i64>(0)?) else {
            continue;
        };
        let rel = pathbytes::from_bytes(r.get_ref(1)?.as_blob()?);
        let Some(name) = rel.file_name().map(Box::<OsStr>::from) else {
            continue;
        };
        let Some(id) = ident::parse(r.get_ref(4)?.as_str()?) else {
            continue;
        };
        let Some(f) = facts.get(&id) else { continue };
        // the folder chain under the root, made as it is first met (rows come in path order:
        // most share the previous row's folder, which is then reused without a lookup)
        let mut parent = rel.parent().unwrap_or(Path::new(""));
        if remote::is_remote(&cat.roots[root as usize].path) {
            parent = parent.parent().unwrap_or(parent);
        }
        if let Some((r0, p0, d0)) = &last
            && *r0 == root
            && p0 == parent
        {
            let dir = *d0;
            push(&mut cat, r, id, f, dir, name)?;
            continue;
        }
        let mut dir = cat.root_dirs[root as usize];
        for c in parent.components() {
            let Component::Normal(part) = c else { continue };
            let key = (dir, part.to_os_string());
            dir = match child.get(&key) {
                Some(&d) => d,
                None => {
                    let d = cat.dirs.len() as u32;
                    cat.dirs.push(Dir {
                        root,
                        parent: Some(dir),
                        name: key.1.clone(),
                        children: Vec::new(),
                        items: Vec::new(),
                        total: 0,
                        bytes: 0,
                    });
                    cat.dirs[dir as usize].children.push(d);
                    child.insert(key, d);
                    d
                }
            };
        }
        last = Some((root, parent.to_path_buf(), dir));
        push(&mut cat, r, id, f, dir, name)?;
    }
    finish(&mut cat);
    crate::films::find(conn, &mut cat)?;
    cat.playlists = playlists(conn, &cat, &off)?;
    Ok(cat)
}

/// The playlists of the servers that show; one with no song here is left out.
fn playlists(conn: &Connection, cat: &Catalog, off: &[i64]) -> rusqlite::Result<Vec<Playlist>> {
    let mut st = conn.prepare("SELECT root_id, name, songs FROM playlists ORDER BY name, id")?;
    let mut rows = st.query([])?;
    let mut at: HashMap<Id, u32> = HashMap::new();
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        if off.contains(&r.get(0)?) {
            continue;
        }
        if at.is_empty() {
            let songs = cat.songs.iter().zip(0..);
            at = songs.map(|(s, i)| (cat.item_id(s.item), i)).collect();
        }
        let mut seen = HashSet::new();
        let songs: Vec<u32> = (r.get_ref(2)?.as_blob()?.as_chunks().0.iter())
            .filter_map(|id| at.get(id).copied())
            .filter(|&i| seen.insert(i))
            .collect();
        if !songs.is_empty() {
            out.push(Playlist {
                name: r.get::<_, String>(1)?.into(),
                songs,
            });
        }
    }
    Ok(out)
}

/// Counts photos that have at least one active rule or model/user category (for the XMP confirm card).
pub fn tagged_photos(conn: &Connection) -> u32 {
    conn.query_row(
        "SELECT count(*) FROM assets WHERE kind = 'image' AND (\
             (is_screenshot = 1 AND id NOT IN (SELECT asset_id FROM tags WHERE tag = 'screenshot' AND rejected = 1)) \
             OR (is_selfie = 1 AND id NOT IN (SELECT asset_id FROM tags WHERE tag = 'selfie' AND rejected = 1)) \
             OR (burst_id IS NOT NULL AND id NOT IN (SELECT asset_id FROM tags WHERE tag = 'burst' AND rejected = 1)) \
             OR (width > 0 AND height > 0 AND width >= 2.2 * height AND id NOT IN (SELECT asset_id FROM tags WHERE tag = 'ultrawide' AND rejected = 1)) \
             OR (width > 0 AND height > 0 AND height >= 3.4 * width AND id NOT IN (SELECT asset_id FROM tags WHERE tag = 'panorama' AND rejected = 1)) \
             OR EXISTS (SELECT 1 FROM tags t WHERE t.asset_id = assets.id AND t.rejected = 0 AND t.source IN (1, 2))\
         )",
        [],
        |r| r.get::<_, u32>(0),
    )
    .unwrap_or(0)
}

/// An asset's facts the views use.
struct Facts {
    /// A song's tags (audio only).
    tags: Option<Box<Song>>,
    kind: Kind,
    width: u32,
    height: u32,
    taken: Option<i64>,
    duration_ms: u32,
    favorite: bool,
    /// The content id (the item's own id until its bytes change).
    content: Id,
}

/// Adds the item of path row `r` to folder `dir`.
fn push(
    cat: &mut Catalog,
    r: &rusqlite::Row<'_>,
    id: Id,
    f: &Facts,
    dir: u32,
    name: Box<OsStr>,
) -> rusqlite::Result<()> {
    let mtime_s = r.get::<_, i64>(3)?.div_euclid(1000);
    let size = r.get::<_, i64>(2)?.max(0) as u64;
    let kind = f.kind;
    let item = Item {
        id: f.content,
        kind,
        dir,
        name,
        size,
        width: f.width,
        height: f.height,
        date: item_date(f.taken, mtime_s),
        modified: mtime_s,
        duration_ms: f.duration_ms,
        favorite: f.favorite,
        file: file_key(r.get::<_, i64>(0)?, r.get_ref(1)?.as_blob()?),
    };
    match kind {
        Kind::Image => cat.images += 1,
        Kind::Video => cat.videos += 1,
        Kind::Audio => cat.audio += 1,
    }
    let i = cat.items.len() as u32;
    if f.content != id {
        cat.item_ids.insert(i, id);
    }
    if let Some(t) = &f.tags {
        cat.songs.push(Song {
            item: i,
            ..(**t).clone()
        });
    }
    let d = &mut cat.dirs[dir as usize];
    d.items.push(i);
    d.bytes += size;
    // (the library's size is what it takes of this computer)
    if !remote::is_remote(&cat.roots[d.root as usize].path) {
        cat.sizes.by_kind[Sizes::slot(kind)] += size;
    }
    cat.sizes.by_root[d.root as usize] += size;
    cat.items.push(item);
    Ok(())
}

/// The key of a path: a hash of its root and its bytes (`Item::file`).
fn file_key(root: i64, rel: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    root.hash(&mut h);
    rel.hash(&mut h);
    h.finish()
}

/// The natural-order rank of each text, lower-cased and compared as the file lists are (equal
/// texts share a rank; `None` ranks last). One key per distinct text.
fn ranks<'a>(texts: impl Iterator<Item = Option<&'a str>>) -> Vec<u32> {
    let lower: Vec<Option<String>> = texts.map(|t| t.map(str::to_lowercase)).collect();
    let mut distinct: Vec<&str> = lower.iter().flatten().map(String::as_str).collect();
    distinct.sort_unstable();
    distinct.dedup();
    let mut keyed: Vec<_> = distinct.into_iter().map(|t| (natural::key(t), t)).collect();
    keyed.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let rank: HashMap<&str, u32> = keyed.iter().zip(0..).map(|((_, t), r)| (*t, r)).collect();
    lower
        .iter()
        .map(|t| t.as_deref().map_or(u32::MAX, |t| rank[t]))
        .collect()
}

/// What a name begins with, in the order Explorer and Files list them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Initial {
    Sign,
    Figure,
    /// Upper case, without its accent (`É` is under `E`).
    Letter(char),
}

impl Initial {
    pub fn of(name: &str) -> Initial {
        match name.chars().next() {
            Some(c) if c.is_numeric() => Initial::Figure,
            Some(c) if c.is_alphabetic() => {
                let c = plain(c);
                Initial::Letter(c.to_uppercase().next().unwrap_or(c))
            }
            _ => Initial::Sign,
        }
    }
}

/// A Latin letter without its accent, in lower case; any other character as it is.
fn plain(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ď' => 'd',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ğ' => 'g',
        'ì'..='ï' | 'ī' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ř' => 'r',
        'ś' | 'ş' | 'š' | 'ș' => 's',
        'ť' | 'ț' => 't',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        c => c,
    }
}

/// Each name's place among them as file managers list them: signs, figures, then letters, in
/// natural order (`IMG_2` before `IMG_10`), case and accents ignored; names that are the same
/// share one.
pub fn ranks_of<'a>(names: impl Iterator<Item = &'a OsStr>) -> Vec<u32> {
    let mut keyed: Vec<((Initial, natural::Key, &OsStr), u32)> = names
        .zip(0..)
        .map(|(n, i)| {
            let name = n.to_string_lossy();
            let first = Initial::of(&name);
            let key = match name.is_ascii() {
                true => natural::key(&name),
                false => natural::key(&name.chars().map(plain).collect::<String>()),
            };
            ((first, key, n), i)
        })
        .collect();
    keyed.sort_unstable();
    let mut ranks = vec![0; keyed.len()];
    let mut rank = 0;
    for (at, (key, i)) in keyed.iter().enumerate() {
        rank += u32::from(at > 0 && keyed[at - 1].0 != *key);
        ranks[*i as usize] = rank;
    }
    ranks
}

/// Orders the lists and counts the totals.
fn finish(cat: &mut Catalog) {
    cat.name_ranks();
    let items = &cat.items;
    let newest_first = |a: &u32, b: &u32| {
        let (x, y) = (&items[*a as usize], &items[*b as usize]);
        y.date.cmp(&x.date).then_with(|| x.name.cmp(&y.name))
    };
    let mut timeline: Vec<u32> = (0..items.len() as u32)
        .filter(|&i| items[i as usize].kind != Kind::Audio)
        .collect();
    timeline.sort_unstable_by(newest_first);
    cat.timeline = timeline;
    let title = |s: &Song| -> String {
        match &s.title {
            Some(t) => t.to_lowercase(),
            None => items[s.item as usize].name.to_string_lossy().to_lowercase(),
        }
    };
    // (artist, album, disc, track, then title; natural order, lower case). B1: building natural
    // keys inside the comparison cost ~10M key builds (~1 s) for 100k songs. Now the distinct
    // artists and albums (a few hundred) are ranked once, the songs sort on four integers, and
    // a title key is built only for songs that tie on all four (an untagged album).
    let songs = std::mem::take(&mut cat.songs);
    let artists = ranks(songs.iter().map(|s| s.artist.as_deref()));
    let albums = ranks(songs.iter().map(|s| s.album.as_deref()));
    let mut order: Vec<(u32, u32, u32, u32, u32)> = (0..songs.len())
        .map(|i| {
            (
                artists[i],
                albums[i],
                songs[i].disc,
                songs[i].track,
                i as u32,
            )
        })
        .collect();
    order.sort_unstable();
    let mut start = 0;
    while start < order.len() {
        let same = |o: &(u32, u32, u32, u32, u32)| {
            o.0 == order[start].0
                && o.1 == order[start].1
                && o.2 == order[start].2
                && o.3 == order[start].3
        };
        let end = start + order[start..].iter().take_while(|o| same(o)).count();
        if end - start > 1 {
            order[start..end]
                .sort_by_cached_key(|o| (natural::key(&title(&songs[o.4 as usize])), o.4));
        }
        start = end;
    }
    let mut slots: Vec<Option<Song>> = songs.into_iter().map(Some).collect();
    cat.songs = order
        .iter()
        .filter_map(|o| slots[o.4 as usize].take())
        .collect();
    for d in &mut cat.dirs {
        d.items.sort_unstable_by(newest_first);
    }
    // each folder's newest item, itself and below (children come after their parent)
    let mut newest: Vec<i64> = cat
        .dirs
        .iter()
        .map(|d| {
            d.items
                .iter()
                .map(|&i| items[i as usize].date)
                .max()
                .unwrap_or(i64::MIN)
        })
        .collect();
    for i in (0..cat.dirs.len()).rev() {
        if let Some(p) = cat.dirs[i].parent {
            newest[p as usize] = newest[p as usize].max(newest[i]);
        }
    }
    // subfolders newest first (the board's `2026, 2025`; `Wadi Rum trip, Amman, …`), then by
    // name in natural order
    let names: Vec<OsString> = cat.dirs.iter().map(|d| d.name.clone()).collect();
    for d in &mut cat.dirs {
        d.children.sort_by(|a, b| {
            newest[*b as usize].cmp(&newest[*a as usize]).then_with(|| {
                lucidra_media::image::natural::cmp(
                    &names[*a as usize].to_string_lossy(),
                    &names[*b as usize].to_string_lossy(),
                )
            })
        });
    }
    // totals bottom up (children always come after their parent)
    for i in (0..cat.dirs.len()).rev() {
        let own = cat.dirs[i].items.len() as u32;
        let total = own + cat.dirs[i].total;
        cat.dirs[i].total = total;
        if let Some(p) = cat.dirs[i].parent {
            cat.dirs[p as usize].total += total;
        }
    }
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
