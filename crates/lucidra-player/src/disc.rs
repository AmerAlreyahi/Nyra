// SPDX-License-Identifier: GPL-3.0-or-later
//! What is on a DVD or a Blu-ray (docs/specs/discs.md): its name, its titles and how long each is, read from
//! the disc's own small files. A disc is a folder holding `VIDEO_TS` or `BDMV` (one in a drive looks like that
//! too), or an image of one (`.iso`). mpv plays it; what it says of a disc's titles changes from version to
//! version, so that is read here.
use std::path::{Path, PathBuf};

mod bluray;
mod dvd;
mod iso;
#[cfg(test)]
#[path = "disc_tests.rs"]
mod tests;

/// The largest of the disc's own files read here (a DVD's are under 1 MB, a Blu-ray's list under 100 kB).
const MAX_FILE: u64 = 8 << 20;
/// A title shorter than this is a logo or a black screen, as mpv has it (s).
const SHORTEST: f64 = 1.0;
/// No disc has more titles worth a row; one made to confuse has hundreds.
const MAX_TITLES: usize = 200;
/// Sectors looked at for a film's scrambling.
const MIDDLE: u64 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dvd,
    BluRay,
}

impl Kind {
    /// What it is called in every language.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Dvd => "DVD",
            Kind::BluRay => "Blu-ray",
        }
    }
}

/// One of a disc's films.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Title {
    /// As the disc counts: a DVD's title from 1, a Blu-ray's playlist.
    pub number: u32,
    pub secs: f64,
}

/// A disc, or the image of one.
#[derive(Debug, Clone, PartialEq)]
pub struct Disc {
    pub kind: Kind,
    /// What the disc calls itself; empty when it says nothing worth showing.
    pub name: String,
    /// In the disc's order; empty when they could not be read (the image of a Blu-ray): the main film plays.
    pub titles: Vec<Title>,
    /// It has a copy protection: should it not play, that is why.
    pub locked: bool,
    /// What mpv is given: the folder holding `VIDEO_TS` or `BDMV`, or the image.
    pub root: PathBuf,
}

/// Which part of a disc plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pick {
    /// The longest title.
    #[default]
    Film,
    /// [`Title::number`].
    Title(u32),
    /// The disc's own menu.
    Menu,
}

/// What is pressed in a disc's own menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    /// To the menu, from anywhere on the disc.
    Menu,
    Up,
    Down,
    Left,
    Right,
    Select,
    /// Out of it again.
    Back,
    /// The mouse is at this part of the picture's width and height (0 to 1).
    Point(f32, f32),
    Press(f32, f32),
}

impl Disc {
    /// The place in [`Disc::titles`] of what mpv calls edition `n` ([`crate::VideoEvent::DiscTitle`]): a DVD's
    /// title, from 0. A Blu-ray's are counted in an order of mpv's own.
    pub fn edition(&self, n: i64) -> Option<usize> {
        let n = u32::try_from(n).ok()?.checked_add(1)?;
        (self.kind == Kind::Dvd)
            .then(|| self.place(Pick::Title(n)))
            .flatten()
    }

    /// The longest title's place in [`Disc::titles`] (the first, of two as long).
    pub fn film(&self) -> Option<usize> {
        let longest = self.titles.iter().map(|t| t.secs).fold(0.0, f64::max);
        self.titles.iter().position(|t| t.secs >= longest)
    }

    /// The place in [`Disc::titles`] of what `pick` plays.
    pub fn place(&self, pick: Pick) -> Option<usize> {
        match pick {
            Pick::Film => self.film(),
            Pick::Title(n) => self.titles.iter().position(|t| t.number == n),
            Pick::Menu => None,
        }
    }

    /// mpv's address of `pick`.
    pub(crate) fn address(&self, pick: Pick) -> String {
        let pick = match (pick, self.film()) {
            // (named, so that the list and the film always agree)
            (Pick::Film, Some(at)) => Pick::Title(self.titles[at].number),
            (pick, _) => pick,
        };
        match (self.kind, pick) {
            (Kind::Dvd, Pick::Film) => "dvd://".into(),
            // (mpv counts a DVD's from 0)
            (Kind::Dvd, Pick::Title(n)) => format!("dvd://{}", n.saturating_sub(1)),
            (Kind::Dvd, Pick::Menu) => "dvd://menu".into(),
            (Kind::BluRay, Pick::Film) => "bd://".into(),
            (Kind::BluRay, Pick::Title(n)) => format!("bd://mpls/{n}"),
            (Kind::BluRay, Pick::Menu) => "bd://menu".into(),
        }
    }
}

/// An image of a disc, by its name.
pub fn is_image(path: &Path) -> bool {
    (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case("iso"))
}

/// Something that could be a disc, by its name: an image, or one of the files a disc is opened by.
pub fn is_disc(path: &Path) -> bool {
    is_image(path)
        || path.file_name().is_some_and(|n| {
            ["VIDEO_TS.IFO", "index.bdmv", "MovieObject.bdmv"]
                .iter()
                .any(|k| n.eq_ignore_ascii_case(k))
        })
}

/// The disc at `path`: a folder holding one (or its `VIDEO_TS` or `BDMV`), one of the files it is opened by, or
/// an image (reads a few small files: never on the UI's thread). `None`: it is none.
pub fn look(path: &Path) -> Option<Disc> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        return match is_image(path) {
            true => iso::look(path),
            false if is_disc(path) => folder(path.parent()?),
            false => None,
        };
    }
    meta.is_dir().then(|| folder(path))?
}

/// The same, looking only where the name or a folder says there may be one.
pub(crate) fn look_if_one(path: &Path) -> Option<Disc> {
    (is_disc(path) || path.is_dir()).then(|| look(path))?
}

/// The files of a disc, by their names in capitals with `/` between, wherever they are kept.
trait Files {
    /// The names in the folder `dir`.
    fn list(&mut self, dir: &str) -> Vec<String>;
    /// A file whole; `None` when it is not there or larger than [`MAX_FILE`].
    fn read(&mut self, name: &str) -> Option<Vec<u8>>;
    /// [`MIDDLE`] sectors out of a film's middle (fewer when it has fewer).
    fn middle(&mut self, name: &str) -> Option<Vec<u8>>;
}

/// A disc as a folder. (The names' case is the system's that mounted it: each part is looked for.)
struct Folder(PathBuf);

impl Folder {
    fn find(&self, name: &str) -> Option<PathBuf> {
        name.split('/').try_fold(self.0.clone(), |at, part| {
            let plain = at.join(part);
            if plain.exists() {
                return Some(plain);
            }
            let here = std::fs::read_dir(&at).ok()?;
            (here.flatten().map(|e| e.path()))
                .find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part)))
        })
    }
}

impl Files for Folder {
    fn list(&mut self, dir: &str) -> Vec<String> {
        let here = self.find(dir).and_then(|d| std::fs::read_dir(d).ok());
        (here.into_iter().flatten().flatten())
            .filter_map(|e| e.file_name().into_string().ok())
            .map(|n| n.to_ascii_uppercase())
            .collect()
    }

    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        let path = self.find(name)?;
        let meta = std::fs::metadata(&path).ok()?;
        (meta.is_file() && meta.len() <= MAX_FILE).then(|| std::fs::read(path).ok())?
    }

    fn middle(&mut self, name: &str) -> Option<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        const SECTOR: u64 = 2048;
        let mut f = std::fs::File::open(self.find(name)?).ok()?;
        let all = f.metadata().ok()?.len();
        let len = all.min(MIDDLE * SECTOR);
        f.seek(SeekFrom::Start((all - len) / SECTOR / 2 * SECTOR))
            .ok()?;
        let mut out = Vec::new();
        f.take(len).read_to_end(&mut out).ok()?;
        Some(out)
    }
}

/// The disc whose folder is `at`, or which `at` is the inner folder of.
fn folder(at: &Path) -> Option<Disc> {
    let holds = |dir: &Path, inner: &str| Folder(dir.to_path_buf()).find(inner).is_some();
    let named = |n: &str| at.file_name().is_some_and(|f| f.eq_ignore_ascii_case(n));
    let root = match ["VIDEO_TS", "BDMV"].iter().any(|n| named(n)) {
        true if !holds(at, "VIDEO_TS") && !holds(at, "BDMV") => at.parent()?,
        _ => at,
    };
    let mut files = Folder(root.to_path_buf());
    let called = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if holds(root, "VIDEO_TS/VIDEO_TS.IFO") {
        return dvd::read(&mut files, called, root);
    }
    match holds(root, "BDMV/PLAYLIST") {
        true => bluray::read(&mut files, called, root),
        false => None,
    }
}

/// A disc's label as words: `COAST_ROAD` is "Coast Road"; a label every disc has is none.
pub fn words(label: &str) -> String {
    let label = label.trim();
    let plain = label.replace(['_', '.'], " ");
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let key: String = (plain.chars().filter(|c| c.is_alphanumeric()))
        .collect::<String>()
        .to_ascii_uppercase();
    const NOTHING: [&str; 12] = [
        "DVD",
        "DVDVIDEO",
        "DVDVOLUME",
        "VIDEOTS",
        "BDMV",
        "BDROM",
        "BLURAY",
        "CDROM",
        "DISC",
        "UNDEFINED",
        "NEW",
        "NEWVOLUME",
    ];
    if key.is_empty() || NOTHING.contains(&key.as_str()) {
        return String::new();
    }
    if plain.chars().any(char::is_lowercase) {
        return plain;
    }
    (plain.split(' '))
        .map(|w| {
            let mut c = w.chars();
            let first = c.next().map(String::from).unwrap_or_default();
            first + &c.as_str().to_lowercase()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The titles worth a row.
fn worth(mut titles: Vec<Title>) -> Vec<Title> {
    if titles.iter().any(|t| t.secs >= SHORTEST) {
        titles.retain(|t| t.secs >= SHORTEST);
    }
    titles.truncate(MAX_TITLES);
    titles
}

/// Big-endian numbers in a file that may be cut short or made to harm: `None` past its end.
fn be16(b: &[u8], at: usize) -> Option<usize> {
    let b = b.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_be_bytes([b[0], b[1]])))
}

fn be32(b: &[u8], at: usize) -> Option<usize> {
    let b = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}
