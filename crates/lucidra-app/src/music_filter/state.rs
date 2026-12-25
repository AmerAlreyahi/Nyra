// SPDX-License-Identifier: GPL-3.0-or-later
//! The filter's live state (AC-MF-1..4): the filter, the search box's text, the open chip, and the
//! last answer. Every change asks the worker (`jobs::blocking`: the filtering never runs on the
//! UI thread) and bumps a generation; an answer of an older one is dropped, and until the new one
//! comes the list keeps showing the last (AC-MF-4). Nothing is saved: a new run starts unfiltered
//! (AC-MF-3).
use std::sync::Arc;

use iced::Task;
use lucidra_kit::popover::Anchor;
use lucidra_library::Catalog;

use super::{Answer, Facet, Field, Filter, Span, Typed, parse_draft};

/// The most suggestions under the search box.
pub const SUGGESTED: usize = 6;

#[derive(Debug, Clone)]
pub enum Msg {
    /// A chip's press: opens its checklist (or closes it).
    Open(Field),
    Close,
    /// A row of the open checklist: ticks or unticks the value.
    Toggle(Field, Box<str>),
    /// A chip's ✕: the field's picks go.
    Remove(Field),
    Clear,
    /// The Favorites chip: only the songs with a heart, or all again.
    Hearts,
    /// Where the songs come from.
    Origin(crate::origin::Origin),
    /// The search box's text changed.
    Draft(String),
    /// Enter in the search box: the token being typed becomes a pick.
    Enter,
    /// A suggestion's press: its value becomes a pick (or a key's name fills the box).
    Pick(Field, Box<str>),
    Complete(Field),
    /// The checklist's own search box.
    PanelSearch(String),
    /// The worker's answer to question `.0` (none: it did not run).
    Done(u64, Option<Arc<Answer>>),
}

/// What the box offers under it.
#[derive(Debug, Clone, PartialEq)]
pub enum Suggest {
    None,
    /// The keys the text begins (`ar` → `artist:`).
    Keys(Vec<Field>),
    /// The values of the field that contain what follows the key, most songs first.
    Values(Field, Vec<(Box<str>, u32)>),
}

#[derive(Debug, Clone)]
pub struct State {
    pub filter: Filter,
    /// The search box's text.
    pub draft: String,
    /// The chip whose checklist is open, and that checklist's search.
    pub open: Option<Field>,
    pub panel_search: String,
    /// The last answer of a non-empty filter (none: show every song).
    pub hits: Option<Arc<Answer>>,
    /// The checklist (or the token's values) the last answer carried.
    pub facet: Option<Facet>,
    /// Where each chip, the search box and the page were last drawn (the panels hang from them).
    pub chips: [Anchor; 7],
    pub input: Anchor,
    pub page: Anchor,
    /// The open checklist's drop (AC-FD-5).
    pub(super) drop: super::drop::Drop,
    generation: u64,
    rewind: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            filter: Filter::default(),
            draft: String::new(),
            open: None,
            panel_search: String::new(),
            hits: None,
            facet: None,
            chips: Default::default(),
            input: Anchor::default(),
            page: Anchor::default(),
            drop: super::drop::hidden(),
            generation: 0,
            rewind: false,
        }
    }
}

impl State {
    /// The field whose values the worker should count: the typed token's, else the open chip's.
    fn want(&self) -> Option<Field> {
        match parse_draft(&self.draft) {
            Typed::Token(f, _) => Some(f),
            Typed::Words(_) => self.open,
        }
    }

    /// Asks the worker (or settles without it when there is nothing to filter or count).
    pub fn refresh(&mut self, cat: Option<&Arc<Catalog>>) -> Task<Msg> {
        self.generation += 1;
        let want = self.want();
        if self.filter.is_empty() {
            self.hits = None;
        }
        if want.is_none() {
            self.facet = None;
        }
        let Some(cat) = cat.cloned() else {
            return Task::none();
        };
        if self.filter.is_empty() && want.is_none() {
            return Task::none();
        }
        let (n, filter) = (self.generation, self.filter.clone());
        Task::perform(
            crate::jobs::blocking("lucidra-music-filter", move || {
                Arc::new(super::run(&filter, &cat, want))
            }),
            move |a| Msg::Done(n, a),
        )
    }

    /// The number of the last question (the worker's answer carries it back).
    pub fn asked(&self) -> u64 {
        self.generation
    }

    /// The list should go back to its top (the filter changed under it); once.
    pub fn take_rewind(&mut self) -> bool {
        std::mem::take(&mut self.rewind)
    }

    /// Esc: closes the open checklist, or empties the suggestions. Whether it did anything.
    pub fn escape(&mut self) -> bool {
        let before = self.open;
        let done = match (self.open.take(), parse_draft(&self.draft)) {
            (Some(_), _) => true,
            (None, Typed::Token(..)) => {
                self.draft.clear();
                self.facet = None;
                true
            }
            _ => false,
        };
        self.sync_drop(before);
        done
    }

    fn changed(&mut self, cat: Option<&Arc<Catalog>>) -> Task<Msg> {
        self.rewind = true;
        self.refresh(cat)
    }

    pub fn update(&mut self, msg: Msg, cat: Option<&Arc<Catalog>>) -> Task<Msg> {
        let before = self.open;
        let task = self.step(msg, cat);
        self.sync_drop(before);
        task
    }

    fn step(&mut self, msg: Msg, cat: Option<&Arc<Catalog>>) -> Task<Msg> {
        match msg {
            Msg::Open(f) => {
                self.open = (self.open != Some(f)).then_some(f);
                self.panel_search.clear();
                if matches!(parse_draft(&self.draft), Typed::Token(..)) {
                    self.draft.clear();
                }
                let ask = self.refresh(cat);
                match self.open {
                    Some(_) => Task::batch([ask, iced::widget::operation::focus(super::PANEL_ID)]),
                    None => ask,
                }
            }
            Msg::Close => {
                self.open = None;
                self.refresh(cat)
            }
            Msg::Toggle(f, v) => {
                self.filter.toggle(f, &v);
                self.changed(cat)
            }
            Msg::Remove(f) => {
                self.filter.remove(f);
                self.changed(cat)
            }
            Msg::Hearts => {
                self.filter.hearts ^= true;
                self.changed(cat)
            }
            Msg::Origin(o) => {
                self.filter.origin = o;
                self.changed(cat)
            }
            Msg::Clear => {
                self.filter.clear();
                self.draft.clear();
                self.open = None;
                self.changed(cat)
            }
            Msg::Draft(text) => {
                // (Backspace in an empty box sends the empty text again: the last token goes)
                if text.is_empty() && self.draft.is_empty() {
                    if self.filter.picks.pop().is_none() {
                        return Task::none();
                    }
                    return self.changed(cat);
                }
                self.draft = text;
                match parse_draft(&self.draft) {
                    Typed::Token(..) => {
                        self.filter.words.clear();
                        self.open = None;
                    }
                    Typed::Words(w) => self.filter.words = w.to_string(),
                }
                self.changed(cat)
            }
            Msg::Enter => {
                let Typed::Token(field, typed) = parse_draft(&self.draft) else {
                    return Task::none();
                };
                if typed.is_empty() {
                    return Task::none();
                }
                // (the value typed whole if it is a value, else the top suggestion, else as typed)
                let value = match self.suggest() {
                    Suggest::Values(_, rows) => (rows.iter())
                        .find(|(v, _)| v.to_lowercase() == typed.to_lowercase())
                        .or(rows.first())
                        .map(|(v, _)| v.clone()),
                    _ => None,
                }
                .or_else(|| (!typed.is_empty()).then(|| typed.into()));
                match value {
                    Some(v) => self.pick(field, &v, cat),
                    None => Task::none(),
                }
            }
            Msg::Pick(f, v) => self.pick(f, &v, cat),
            Msg::Complete(f) => {
                self.draft = format!("{}:", f.key());
                self.filter.words.clear();
                self.changed(cat)
            }
            Msg::PanelSearch(t) => {
                self.panel_search = t;
                Task::none()
            }
            Msg::Done(n, Some(a)) if n == self.generation => {
                self.facet = a.facet.clone();
                self.hits = (!self.filter.is_empty()).then_some(a);
                Task::none()
            }
            Msg::Done(..) => Task::none(),
        }
    }

    /// A token is made: `value` of `field` is picked, the box empties.
    fn pick(&mut self, field: Field, value: &str, cat: Option<&Arc<Catalog>>) -> Task<Msg> {
        if !self.filter.has(field, value) {
            self.filter.picks.push((field, value.into()));
        }
        self.draft.clear();
        self.changed(cat)
    }

    /// What to offer under the box now.
    pub fn suggest(&self) -> Suggest {
        match parse_draft(&self.draft) {
            Typed::Words(w) if !w.is_empty() && !w.contains(char::is_whitespace) => {
                let keys: Vec<Field> = (Field::ALL.into_iter())
                    .filter(|f| f.key().starts_with(&w.to_lowercase()))
                    .collect();
                match keys.is_empty() {
                    true => Suggest::None,
                    false => Suggest::Keys(keys),
                }
            }
            Typed::Words(_) => Suggest::None,
            Typed::Token(field, rest) => {
                let Some(facet) = self.facet.as_ref().filter(|f| f.field == field) else {
                    return Suggest::Values(field, Vec::new());
                };
                let rest = rest.to_lowercase();
                let mut rows: Vec<(Box<str>, u32)> = (facet.rows.iter())
                    .filter(|(v, _)| v.to_lowercase().contains(&rest))
                    .cloned()
                    .collect();
                rows.sort_by_key(|r| std::cmp::Reverse(r.1));
                // (a range of years: offered as one row, with the songs of its years)
                if field == Field::Year
                    && let Some(span) = Span::parse(&rest).filter(|s| s.from != s.to)
                {
                    let n = (facet.rows.iter())
                        .filter(|(y, _)| y.parse().is_ok_and(|y| span.has(y)))
                        .map(|r| r.1)
                        .sum();
                    rows.insert(0, (rest.as_str().into(), n));
                }
                rows.truncate(SUGGESTED);
                Suggest::Values(field, rows)
            }
        }
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
