// SPDX-License-Identifier: GPL-3.0-or-later
//! The Films page's state (docs/specs/films.md): the films and series it lists, what was left half way, the open series,
//! and where its tiles sit (what is drawn is what is asked for). Nothing here looks at the disk.
use std::ops::Range;

use lucidra_core::settings::Resume;
use lucidra_library::films::Film;

use super::*;

/// The room between tiles, both ways.
pub const GAP: f32 = 16.0;
/// The words under a picture.
pub const CAPTION: f32 = 46.0;
/// A heading, with its room below.
pub const HEAD: f32 = 44.0;
/// The narrowest a poster is, and a film that was left half way.
const POSTER: f32 = 132.0;
const WIDE: f32 = 230.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kinds {
    #[default]
    All,
    Films,
    Series,
}

/// A film, or a series with its episodes: a run of `Catalog::films`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub films: Range<usize>,
    pub series: bool,
}

/// A film that was left half way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Going {
    /// An index into `Catalog::films`.
    pub film: usize,
    /// How much of it was seen (0 to 1), and the minutes left.
    pub share: f32,
    pub left: u32,
}

#[derive(Debug, Clone)]
pub enum FilmMsg {
    Kind(Kinds),
    /// A series, by its name.
    Open(Box<str>),
    Close,
    Season(u16),
    Scrolled(f32, f32),
    /// Play this item (by its id: a catalog may come in between).
    Play(u32, Id),
}

/// A season, as the page's switch says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Season(pub u16);

impl std::fmt::Display for Season {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = crate::i18n::s();
        match self.0 {
            0 => f.write_str(s.fm_specials),
            n => f.write_str(&crate::i18n::fmt(s.fm_season, &[&n])),
        }
    }
}

#[derive(Debug, Default)]
pub struct FilmsView {
    pub kind: Kinds,
    pub entries: Vec<Entry>,
    pub going: Vec<Going>,
    /// The open series, by its name: a new catalog numbers them anew.
    pub open: Option<Box<str>>,
    pub season: u16,
    /// The open series' seasons.
    pub seasons: Vec<Season>,
    pub names: Vec<String>,
    pub scroll: (f32, f32),
    /// What `going` was made from.
    from: (u64, Vec<Resume>),
}

pub const FILMS_ID: &str = "library-films";

fn same_series(a: &Film, b: &Film) -> bool {
    a.episode.is_some() && b.episode.is_some() && a.title.to_lowercase() == b.title.to_lowercase()
}

/// The films of `cat` as the page lists them: each film, and each series once.
pub fn entries(films: &[Film]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for (i, f) in films.iter().enumerate() {
        match out.last_mut() {
            Some(e) if same_series(&films[e.films.start], f) => e.films.end = i + 1,
            _ => out.push(Entry {
                films: i..i + 1,
                series: f.episode.is_some(),
            }),
        }
    }
    out
}

/// The seasons of a series, in order.
pub fn seasons(films: &[Film]) -> Vec<u16> {
    let mut all: Vec<u16> = films.iter().filter_map(|f| Some(f.episode?.0)).collect();
    all.dedup();
    all
}

impl FilmsView {
    /// The entries the chips let through.
    pub fn shown(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| match self.kind {
            Kinds::All => true,
            Kinds::Films => !e.series,
            Kinds::Series => e.series,
        })
    }

    fn set_seasons(&mut self, films: &[Film]) {
        self.seasons = seasons(films).into_iter().map(Season).collect();
        self.names = self.seasons.iter().map(ToString::to_string).collect();
        // (the one shown has no episode left)
        if !self.seasons.contains(&Season(self.season)) {
            self.season = self.seasons.first().map_or(0, |s| s.0);
        }
    }

    /// There are films and series: the chips tell them apart.
    pub fn both(&self) -> bool {
        self.entries.iter().any(|e| e.series) && self.entries.iter().any(|e| !e.series)
    }

    /// The open series.
    pub fn series(&self, films: &[Film]) -> Option<Entry> {
        let name = self.open.as_ref()?.to_lowercase();
        let of = |e: &&Entry| e.series && films[e.films.start].title.to_lowercase() == name;
        self.entries.iter().find(of).cloned()
    }

    /// The episode to go on with: the first that was not watched to its end, else the first.
    pub fn next(&self, films: &[Film], e: &Entry) -> usize {
        e.films
            .clone()
            .find(|&i| !films[i].seen)
            .unwrap_or(e.films.start)
    }
}

/// Where the page's tiles sit, `width` wide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    pub cols: usize,
    /// A poster's width and height.
    pub poster: (f32, f32),
    pub wide_cols: usize,
    pub wide: (f32, f32),
    /// The films left half way stand above.
    pub going: bool,
}

impl Plan {
    pub fn of(width: f32, going: bool) -> Plan {
        let fit = |least: f32| -> (usize, f32) {
            let cols = (((width + GAP) / (least + GAP)).floor() as usize).max(1);
            (
                cols,
                ((width - GAP * (cols - 1) as f32) / cols as f32)
                    .max(32.0)
                    .floor(),
            )
        };
        let ((cols, w), (wide_cols, wide)) = (fit(POSTER), fit(WIDE));
        Plan {
            cols,
            poster: (w, (w * 1.5).round()),
            wide_cols,
            wide: (wide, (wide * 0.42).round()),
            going,
        }
    }

    pub fn wide_pitch(&self) -> f32 {
        self.wide.1 + CAPTION + GAP
    }

    pub fn pitch(&self) -> f32 {
        self.poster.1 + CAPTION + GAP
    }

    /// Where the first row of posters starts.
    pub fn top(&self) -> f32 {
        let above = if self.going {
            HEAD + self.wide_pitch()
        } else {
            0.0
        };
        above + HEAD
    }

    /// The rows of posters (of `n`) near the screen: scrolled to `y`, `h` high.
    pub fn rows(&self, y: f32, h: f32, n: usize) -> Range<usize> {
        let all = n.div_ceil(self.cols);
        let at = |y: f32| ((y - self.top()) / self.pitch()).max(0.0) as usize;
        at(y - h).min(all)..(at(y + 2.0 * h) + 1).min(all)
    }
}

impl Library {
    pub(super) fn make_films(&mut self, cat: &Catalog) {
        self.films.entries = entries(&cat.films);
        match self.films.series(&cat.films) {
            Some(e) => self.films.set_seasons(&cat.films[e.films]),
            None => self.films.open = None,
        }
        self.films.from.0 = 0; // (its numbers are the old catalog's)
        self.films.going.clear();
    }

    /// The films left half way, the last watched first. Made again when the catalog or the list changed.
    pub fn follow_going(&mut self, resume: &[Resume]) {
        // (another language)
        if self.films.seasons.first().map(ToString::to_string).as_ref() != self.films.names.first()
        {
            self.films.names = self.films.seasons.iter().map(ToString::to_string).collect();
        }
        let Some(cat) = &self.catalog else { return };
        if self.films.from.0 == self.generation && self.films.from.1 == resume {
            return;
        }
        let of = |r: &Resume| {
            let item = cat.find(std::path::Path::new(&r.path))?;
            let film = cat.films.iter().position(|f| f.item == item)?;
            let all = cat.items[item as usize].duration_ms as f64 / 1000.0;
            (all > 0.0 && r.at < all).then(|| Going {
                film,
                share: (r.at / all) as f32,
                left: ((all - r.at) / 60.0).ceil() as u32,
            })
        };
        self.films.going = match cat.films.is_empty() {
            true => Vec::new(),
            false => resume.iter().filter_map(of).collect(),
        };
        self.films.from = (self.generation, resume.to_vec());
    }

    pub(super) fn film_msg(&mut self, m: FilmMsg, fx: &mut Effects) -> Task<Msg> {
        let top = || {
            let zero = iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 };
            iced::widget::operation::scroll_to(FILMS_ID, zero)
        };
        match m {
            FilmMsg::Kind(k) => self.films.kind = k,
            FilmMsg::Open(name) => {
                let Some(cat) = self.catalog.clone() else {
                    return Task::none();
                };
                self.films.open = Some(name);
                let Some(e) = self.films.series(&cat.films) else {
                    self.films.open = None;
                    return Task::none();
                };
                self.films.set_seasons(&cat.films[e.films.clone()]);
                let next = self.films.next(&cat.films, &e);
                self.films.season = cat.films[next].episode.map_or(0, |e| e.0);
            }
            FilmMsg::Close => self.films.open = None,
            FilmMsg::Season(n) => {
                self.films.season = n;
                return Task::none();
            }
            FilmMsg::Scrolled(y, h) => {
                self.films.scroll = (y, h);
                return Task::none();
            }
            FilmMsg::Play(item, id) => {
                let Some(cat) = &self.catalog else {
                    return Task::none();
                };
                let same = |i: &u32| cat.items.get(*i as usize).is_some_and(|it| it.id == id);
                let item = Some(item).filter(same).or_else(|| {
                    let films = cat.films.iter().map(|f| f.item);
                    films.into_iter().find(same)
                });
                fx.open = item.and_then(|i| cat.path(i)).map(Open::Video);
                return Task::none();
            }
        }
        self.films.scroll.0 = 0.0;
        top()
    }

    /// The pictures the page shows near the screen: posters, else the films' own frames. The items, and how many
    /// of the first are on screen.
    pub fn film_pictures(&self, width: f32, h: f32) -> Vec<u32> {
        let Some(cat) = &self.catalog else {
            return Vec::new();
        };
        let picture = |f: &Film| f.poster.unwrap_or(f.item);
        if let Some(e) = self.films.series(&cat.films) {
            let films = &cat.films[e.films];
            let season = films
                .iter()
                .filter(|f| f.episode.is_some_and(|e| e.0 == self.films.season));
            return films
                .first()
                .map(picture)
                .into_iter()
                .chain(season.map(|f| f.item))
                .collect();
        }
        let plan = Plan::of(width, !self.films.going.is_empty());
        let shown: Vec<&Entry> = self.films.shown().collect();
        let rows = plan.rows(self.films.scroll.0, h, shown.len());
        let near =
            (rows.start * plan.cols).min(shown.len())..(rows.end * plan.cols).min(shown.len());
        let going = self.films.going.iter().take(plan.wide_cols);
        let going = going.map(|g| cat.films[g.film].item);
        going
            .chain(
                shown[near]
                    .iter()
                    .map(|e| picture(&cat.films[e.films.start])),
            )
            .collect()
    }

    /// The film at `path` was watched to its end; a video that is no film has no such mark.
    pub fn film_seen(&self, path: &std::path::Path) {
        let Some(cat) = &self.catalog else { return };
        let film = cat
            .find(path)
            .and_then(|i| cat.films.iter().find(|f| f.item == i));
        if let Some(f) = film.filter(|f| !f.seen) {
            self.send(Cmd::Seen(cat.item_id(f.item), true));
        }
    }

    /// The user's word on these items (the catalog that comes back shows it).
    pub fn say_film(&self, items: &[u32], word: crate::context::Action) {
        use crate::context::Action;
        let Some(cat) = &self.catalog else { return };
        let ids: Vec<Id> = items.iter().map(|&i| cat.item_id(i)).collect();
        match word {
            Action::IsFilm | Action::NotFilm => self.send(Cmd::Film(ids, word == Action::IsFilm)),
            _ => ids
                .into_iter()
                .for_each(|id| self.send(Cmd::Seen(id, word == Action::Watched))),
        }
    }

    /// Asks for `items`' pictures, `side` px.
    pub fn want_pictures(&mut self, items: Vec<u32>, side: u32) {
        let (Some(cat), Some(cache)) = (self.catalog.clone(), self.cache.clone()) else {
            return;
        };
        let all = 0..items.len();
        self.ask(&cat, cache, items, all, None, &|_| side);
    }
}

#[cfg(test)]
#[path = "films_page_tests.rs"]
mod tests;
