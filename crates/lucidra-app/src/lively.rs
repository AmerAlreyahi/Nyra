// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's animated choices (AC-ML-4, AC-ML-6): each segmented control keeps a [`Thumb`] that
//! glides from the old choice to the new one. `State::update` points every thumb at what the
//! state says after each message (`follow`), the views read it back (`inline`, `spread`), and
//! `moving` keeps the shared frame clock on while one glides.
use std::time::Instant;

use iced::Element;
use lucidra_core::music_view::MusicView;
use lucidra_core::settings::{
    GridLayout, Library, ReplayGain, SaverMode, SlideshowTransition, ViewerZoom,
};
use lucidra_core::settings_v02::{BarStyle, Close, OpenIn, ResumeMode};
use lucidra_kit::anim::Thumb;
use lucidra_kit::motion::Moving;
use lucidra_kit::segmented;

use crate::app::{Message, State};
use crate::library::Filter;

/// The segmented controls that glide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// Justified | Square (the Timeline's and the Videos page's).
    Layout,
    /// Covers | Songs | Artists (the Music page's).
    MusicView,
    ReplayGain,
    Skip,
    CacheSize,
    /// All media | Photos | Videos (the Timeline's chips).
    Filter,
    /// Up next | Info (the expanded player's panel).
    PlayerTab,
    /// All | Films | Series (the Films page's chips).
    FilmKind,
    /// Fade | None (Settings › Viewer › Slideshow transition).
    SlideshowTransition,
    /// Timeline | Last page (Settings › General › Start page).
    StartPage,
    /// Keep in tray | Quit (Settings › General › When you close the window).
    CloseChoice,
    /// Viewer | Library (Settings › General › Open files in).
    OpenIn,
    /// Ask | Always | Never (Settings › Player › Resume playback).
    ResumeMode,
    /// Fit | Fill | Actual size (Settings › Viewer › Opening size).
    OpeningSize,
    /// Auto | On | Off (Settings › General › Saver mode).
    Saver,
    /// Card | Full width (Settings › Player › Player controls).
    BarStyle,
}

impl Pick {
    pub const ALL: [Pick; 16] = [
        Pick::Layout,
        Pick::MusicView,
        Pick::ReplayGain,
        Pick::Skip,
        Pick::CacheSize,
        Pick::Filter,
        Pick::PlayerTab,
        Pick::FilmKind,
        Pick::SlideshowTransition,
        Pick::StartPage,
        Pick::CloseChoice,
        Pick::OpenIn,
        Pick::ResumeMode,
        Pick::OpeningSize,
        Pick::Saver,
        Pick::BarStyle,
    ];

    /// The index of the option the state has chosen.
    fn choice(self, s: &State) -> usize {
        match self {
            Pick::Layout => match s.settings.library.layout {
                GridLayout::Justified => 0,
                GridLayout::Square => 1,
            },
            Pick::MusicView => match s.settings.library.music_view {
                MusicView::Covers => 0,
                MusicView::Songs => 1,
                MusicView::Artists => 2,
            },
            Pick::ReplayGain => match s.settings.player.replaygain {
                ReplayGain::Off => 0,
                ReplayGain::Track => 1,
                ReplayGain::Album => 2,
            },
            Pick::Skip => usize::from(s.settings.player.skip() != 5),
            Pick::CacheSize => Library::CACHE_GB
                .iter()
                .position(|g| *g == s.settings.library.thumb_cache_gb)
                .unwrap_or(0),
            Pick::Filter => match s.library.filter {
                Filter::All => 0,
                Filter::Photos => 1,
                Filter::Videos => 2,
            },
            Pick::FilmKind => s.library.films.kind as usize,
            Pick::PlayerTab => match s.current.tab {
                crate::current::Tab::UpNext => 0,
                crate::current::Tab::Info => 1,
            },
            Pick::SlideshowTransition => match s.settings.viewer.slideshow_transition {
                SlideshowTransition::Fade => 0,
                SlideshowTransition::None => 1,
            },
            Pick::StartPage => usize::from(s.settings.general.start_last),
            Pick::CloseChoice => usize::from(s.settings.general.close() == Close::Quit),
            Pick::OpenIn => usize::from(s.settings.general.open_in == OpenIn::Library),
            Pick::BarStyle => match s.settings.player.bar {
                BarStyle::Card => 0,
                BarStyle::Wide => 1,
            },
            Pick::ResumeMode => match s.settings.video.resume_mode {
                ResumeMode::Ask => 0,
                ResumeMode::Always => 1,
                ResumeMode::Never => 2,
            },
            Pick::OpeningSize => match s.settings.viewer.zoom_mode {
                ViewerZoom::Fit => 0,
                ViewerZoom::Fill => 1,
                ViewerZoom::Actual => 2,
            },
            Pick::Saver => match s.saver_mode() {
                SaverMode::Auto => 0,
                SaverMode::On => 1,
                SaverMode::Off => 2,
            },
        }
    }
}

/// One thumb per [`Pick`].
#[derive(Debug, Clone, Copy)]
pub struct Thumbs([Thumb; Pick::ALL.len()]);

impl Thumbs {
    /// Every thumb at rest on what `s` has chosen.
    pub fn at_rest(s: &State, now: Instant) -> Thumbs {
        Thumbs(Pick::ALL.map(|p| Thumb::new(p.choice(s), now)))
    }

    /// Every thumb at rest on the first option (a state not yet loaded).
    pub fn at_rest_default(now: Instant) -> Thumbs {
        Thumbs([Thumb::new(0, now); Pick::ALL.len()])
    }

    /// Points every thumb at the state's choice (call after each message).
    pub fn follow(&mut self, s: &State, now: Instant) {
        for p in Pick::ALL {
            self.0[p as usize].choose(p.choice(s), now);
        }
    }

    pub fn get(&self, p: Pick) -> &Thumb {
        &self.0[p as usize]
    }
}

impl Moving for Thumbs {
    fn moving(&self, now: Instant) -> bool {
        self.0.iter().any(|t| t.moving(now))
    }
}

/// The option the thumb leaves and its progress, for `segmented`'s `from` and `glide`.
pub fn thumb<T: Copy>(s: &State, p: Pick, options: &[(T, &str)], chosen: T) -> (T, f32) {
    let t = s.thumbs.get(p);
    (
        options.get(t.from()).map_or(chosen, |o| o.0),
        t.progress(s.now),
    )
}

/// `segmented::inline` whose thumb glides (as wide as its labels).
pub fn inline<'a, T: Copy + PartialEq + 'a>(
    s: &State,
    p: Pick,
    options: &[(T, &'a str)],
    chosen: T,
    on: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let (from, k) = thumb(s, p, options, chosen);
    segmented::inline(options, chosen, from, k, on)
}

/// `segmented::segmented` whose thumb glides (a settings row's control column).
pub fn spread<'a, T: Copy + PartialEq + 'a>(
    s: &State,
    p: Pick,
    options: &[(T, &'a str)],
    chosen: T,
    on: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let (from, k) = thumb(s, p, options, chosen);
    segmented::segmented(options, chosen, from, k, on)
}

/// The Timeline's filter chips with one thumb that glides between them.
pub fn chips<'a>(
    s: &State,
    options: &[(Filter, &'a str)],
    chosen: Filter,
    on: impl Fn(Filter) -> Message + 'a,
) -> Element<'a, Message> {
    let (from, k) = thumb(s, Pick::Filter, options, chosen);
    segmented::filters(options, chosen, from, k, on)
}
