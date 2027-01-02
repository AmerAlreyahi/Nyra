// SPDX-License-Identifier: GPL-3.0-or-later
//! The song's expanded view (docs/specs/floating-player.md AC-FP-7, owner change 2026-12-07:
//! "like the image preview — show only the content that matters"): the whole window, like the
//! photo Viewer — the art large on the stage with the title and byline under it, and only the
//! floating chrome: the top bar (back = collapse, the title, the window buttons), the song
//! controls card (rev 4 §3.2: seek bar with times; volume | shuffle · previous · play · next ·
//! repeat | Up next · ⌄ · ×) and the floating Up next / Info panel. The chrome hides like the
//! Viewer's (2 s still, never over the chrome or with the panel open); the pointer never hides
//! (nothing moves under it). Pure: a function of `State`.
use iced::widget::{Space, column, container, mouse_area, stack};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::header::{Caption, Event as Chrome};
use lucidra_kit::icon::Icon;
use lucidra_kit::media::{self, Stage};
use lucidra_kit::now_playing::Press;
use lucidra_kit::scale::half;
use lucidra_kit::scrubber::Scrubber;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, viewer as v};
use lucidra_kit::{chrome, dir, glass, slider, text};

use super::player::{failure, on, repeat, shown};
use crate::app::{Message, State};
use crate::current::{Msg as Cm, region};
use crate::i18n::Strings;
use crate::player::Msg;

/// The art's side at most (rev 4: 380), and the room it keeps from the chrome.
const ART: f32 = 380.0;
const ART_MIN: f32 = 120.0;
/// The title and byline under the art (two lines and their gaps).
const WORDS_H: f32 = 64.0;
/// The art's corner.
const ART_RADIUS: f32 = 12.0;
/// The volume slider beside its button.
const VOLUME_W: f32 = 72.0;

fn cm(m: Cm) -> Message {
    Message::Current(m)
}

/// The art's side for a stage `w` × `h` (logical px): at most 380, clear of the top bar and the
/// controls card.
pub fn art_side(w: f32, h: f32) -> f32 {
    let room_h = h - 2.0 * (v::TOP_BAR + super::video::CARD_H + v::EDGE) - WORDS_H;
    let room_w = w - 2.0 * v::EDGE;
    ART.min(room_h).min(room_w).max(ART_MIN)
}

/// The whole window while a song is expanded.
pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    view_as(state, s, None)
}

/// The stage; with `fold` the copy that folds away: it shows the words it had (the state may
/// have moved on: the queue cleared).
pub fn view_as<'a>(
    state: &'a State,
    s: &'static Strings,
    fold: Option<&'a Words>,
) -> Element<'a, Message> {
    let pl = &state.player;
    let window = state.window_size;
    let chrome_on = state.current.chrome || pl.failure.is_some();
    let wide = state.song_wide();
    // (wide: the column is open when the remembered panel flag says so; closed, the cover is
    // alone and centred like the narrow layout, owner 2026-12-16)
    let open = wide && state.settings.player.panel;
    // The cover, title and meta: centred on the window when it is narrow (the sheet floats over
    // it and never moves it, owner 2026-12-15); at the start of the layout when it is wide, with
    // the Up next / Info column beside it (boards `SongView-Approved-M12-*`).
    let draw = |words: &Words| -> Element<'a, Message> {
        let (w, h) = (window.width, window.height);
        match open {
            true => container(art_and_words(words, w, h, true, false))
                .center_y(Fill)
                .into(),
            false => container(art_and_words(words, w, h, wide, true))
                .center(Fill)
                .into(),
        }
    };
    let middle: Element<'a, Message> = match (&pl.failure, shown(pl)) {
        _ if fold.is_some() => draw(fold.expect("checked")),
        (Some(f), _) => failure(f, pl.details, s),
        // (a new song's cover and words fade over the old ones)
        (None, Some(_)) => match state.stage.value() {
            // (a state never updated, a golden: the song as it is)
            None => words(state, s).map_or_else(|| Space::new().into(), |x| draw(&x)),
            Some(_) => state.stage.view(state.now, |x| match x {
                Some(x) => draw(x),
                None => Space::new().into(),
            }),
        },
        (None, None) => Space::new().into(),
    };
    let middle: Element<'a, Message> = match (open, &pl.failure, fold) {
        (true, None, _) => wide_layout(state, s, middle),
        _ => container(middle).center(Fill).into(),
    };
    let tint = shown(pl).and_then(|t| crate::covers::tint_of(pl, t));
    let mut layers: Vec<Element<'a, Message>> = vec![backdrop(tint), middle];
    // (it fades out when it hides and in when it comes back: CHROME_OUT / CHROME_IN)
    let alpha = crate::fades::Fades::alpha(&state.fades.song, chrome_on);
    if alpha > 0.0 {
        use lucidra_kit::anim::Edge;
        layers.push(crate::fades::chrome(alpha, Edge::Top, || {
            container(top(state, s)).align_top(Fill).into()
        }));
        layers.push(crate::fades::chrome(alpha, Edge::Bottom, || {
            controls(state, s)
        }));
    }
    if state.sheet_open() || state.fades.panel.visible() {
        layers.push(super::current::panel_layer(state, s));
    }
    // the pointer over the stage shows the chrome (a move, as the Viewer's)
    let stage = mouse_area(stack(layers).width(Fill).height(Fill)).on_move(|p| cm(Cm::Moved(p)));
    glass::scope(stage)
}

/// What the stage says about the song (its art, title and byline), kept by the app as a
/// `Crossfade` so a new track's words and cover fade over the old ones (AC-ML-5).
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    /// The cover (`None`: the note tile).
    pub art: Option<iced::widget::image::Handle>,
    pub title: String,
    /// `artist`, `album`, `year`, `format`, each with whether it is the album (in `accent`).
    pub parts: Vec<(String, bool)>,
}

/// What `words` is made of, as one number: the shown song's file, whether its tags are read and
/// its cover decoded, the language. The app rebuilds the words only when it changes (no
/// `String` per update).
pub fn words_key(state: &State, s: &'static Strings) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let pl = &state.player;
    let t = shown(pl)?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.path.hash(&mut h);
    t.tags.is_some().hash(&mut h);
    t.title.hash(&mut h);
    let art = pl.stage_art.as_ref().map(|(k, _)| k.as_str());
    (art.is_some() && art == t.art_key()).hash(&mut h);
    (s as *const Strings as usize).hash(&mut h);
    Some(h.finish())
}

/// The stage's words now: the song the stage shows, its cover once it is decoded.
pub fn words(state: &State, s: &'static Strings) -> Option<Words> {
    let pl = &state.player;
    let t = shown(pl)?;
    let art = crate::covers::stage_of(pl, t);
    let cd = lucidra_core::cd::is_cd(&t.path);
    let mut parts = Vec::new();
    // (a CD without names has neither: only what it is)
    if !cd || t.artist().is_some() {
        parts.push((t.artist().unwrap_or(s.unknown_artist).to_string(), false));
    }
    if let Some(album) = t.album().filter(|a| !cd || *a != s.cd_kind) {
        parts.push((album.to_string(), true));
    }
    if cd {
        parts.push((s.cd_kind.to_string(), false));
    }
    if let Some(y) = &t.year {
        parts.push((y.clone(), false));
    }
    let format = super::player::details(state, t, s)
        .into_iter()
        .find_map(|d| match d {
            lucidra_kit::waveform::Detail::Text(x) => Some(x),
            _ => None,
        });
    parts.extend(format.map(|x| (x, false)));
    Some(Words {
        art,
        title: t.title.clone(),
        parts,
    })
}

/// The art, the title and `artist · album · year · format` under it (the album in `accent`).
fn art_and_words<'a>(
    words: &Words,
    w: f32,
    h: f32,
    wide: bool,
    centred: bool,
) -> Element<'a, Message> {
    let side = match wide {
        true => wide_side(h),
        false => art_side(w, h),
    };
    let art: Element<'a, Message> = match &words.art {
        Some(h) => lucidra_kit::fade::picture(h.clone())
            .width(side)
            .height(side)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(half(ART_RADIUS))
            .into(),
        // (no cover: a visible tile on the stage in every theme — the raised surface with its
        // rim, the note in `text_sub`; review: it vanished on Sapphire)
        None => container(lucidra_kit::icon::icon(Icon::Music, 64.0).color(c().text_sub))
            .center(side)
            .style(|_| {
                iced::widget::container::Style::default()
                    .background(c().elevated)
                    .border(
                        Border::default()
                            .rounded(half(ART_RADIUS))
                            .width(1)
                            .color(c().rim),
                    )
            })
            .into(),
    };
    let room = match wide {
        true => side + 80.0,
        false => side.max(320.0),
    };
    let title = text::cut(
        &words.title,
        text::size(Role::PAGE_HEAD),
        text::font(Role::PAGE_HEAD),
        room,
    );
    // `artist · album · year · format`, the album in `accent`; each part keeps its own
    // direction and the parts follow the reading order
    let sub = |x: String, colour| -> Element<'a, Message> {
        text::own(Role::ROW_DESC, x).color(colour).into()
    };
    let mut byline: Vec<Element<'a, Message>> = Vec::new();
    for (i, (p, album)) in words.parts.iter().enumerate() {
        if i > 0 {
            byline.push(sub("\u{00B7}".to_string(), c().text_sub));
        }
        let colour = if *album { c().accent } else { c().text_sub };
        byline.push(sub(p.clone(), colour));
    }
    column![
        art,
        Space::new().height(16),
        text::own(Role::PAGE_HEAD, title).color(c().text),
        Space::new().height(4),
        dir::row(byline).spacing(6).align_y(Center),
    ]
    // (full width, so the start side is the block's own: the right in RTL)
    .width(Fill)
    .align_x(match centred {
        false => dir::start(),
        true => iced::alignment::Horizontal::Center,
    })
    .into()
}

/// The wide layout's cover side (board: 420 on 1280 x 800), clear of the top bar and the controls.
fn wide_side(h: f32) -> f32 {
    (h - WIDE_TOP - 190.0).clamp(ART_MIN, 420.0)
}

/// The layout's top edge (board: the tabs at 140 of 800) and the room the controls card keeps
/// at the bottom.
const WIDE_TOP: f32 = 140.0;
const WIDE_BOTTOM: f32 = 130.0;
/// The Up next / Info column's width (board: 520 on 1280 x 800), really capped.
const COLUMN_W: f32 = 520.0;

/// The cover with its words at the start, the Up next / Info column at the end (the right
/// column stays put whichever tab is open: nothing moves the cover).
fn wide_layout<'a>(
    state: &'a State,
    s: &'static Strings,
    left: Element<'a, Message>,
) -> Element<'a, Message> {
    let (w, h) = (state.window_size.width, state.window_size.height);
    let side = wide_side(h);
    let pad = (w * 0.094).round();
    let top = (h * WIDE_TOP / 800.0).max(72.0);
    // (one group, centred in the window: the cover block, then the column at its fixed width)
    let cols = dir::row([
        // (the cover block is centred on the window's height, as when the column is closed: this
        // room is padded off-centre, so the difference is given back)
        container(left)
            .width(side + 100.0)
            .height(Fill)
            .align_y(Center)
            .padding(Padding {
                top: (WIDE_BOTTOM - top).max(0.0),
                bottom: (top - WIDE_BOTTOM).max(0.0),
                ..Padding::ZERO
            })
            .into(),
        container(super::current::column(state, s))
            .width(Fill)
            .into(),
    ])
    .spacing(0);
    container(
        container(cols)
            .width(Fill)
            .max_width(side + 100.0 + COLUMN_W),
    )
    .width(Fill)
    .height(Fill)
    .align_x(Center)
    .padding(Padding {
        top,
        right: pad,
        bottom: WIDE_BOTTOM,
        left: pad,
    })
    .into()
}

/// The page's backdrop: the cover's colour washed over the theme's stage, 160 deg, light to dark
/// (the boards' blurred art). It is made from the art's mean colour the cover worker already
/// computed (once per track, off the UI thread): no per-frame work, nothing to cache.
// ponytail: one hue in three tones; a real 2-3 colour palette from the worker's decode when a
// cover has two strong colours (the board's art shows four).
fn backdrop<'a>(tint: Option<iced::Color>) -> Element<'a, Message> {
    let stage = media::stage(Stage::Theme, Space::new());
    let Some(t) = tint else {
        return stage;
    };
    let tone =
        |k: f32| iced::Color::from_rgb((t.r * k).min(1.0), (t.g * k).min(1.0), (t.b * k).min(1.0));
    // (translucent stops over the theme's stage: the stage still shows through, as the board's
    // dimmed, blurred art)
    let gradient = iced::gradient::Linear::new(iced::Radians(160f32.to_radians()))
        .add_stop(0.0, tone(0.55).scale_alpha(0.55))
        .add_stop(0.45, tone(1.0).scale_alpha(0.40))
        .add_stop(1.0, tone(1.35).scale_alpha(0.40));
    let wash = container(Space::new())
        .width(Fill)
        .height(Fill)
        .style(move |_| {
            iced::widget::container::Style::default()
                .background(iced::Background::Gradient(gradient.into()))
        });
    stack![stage, wash].into()
}

/// The top bar (the Viewer's): back (collapse to the pill) and the title at the start, the
/// window buttons at the end; its free space drags the window.
fn top<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let mut start: Vec<Element<'a, Message>> = Vec::new();
    if cfg!(target_os = "macos") {
        start.push(Space::new().width(super::TRAFFIC_LIGHTS_W - 12.0).into());
    }
    start.push(ft::glass(Action::new(
        Icon::Back.directed(),
        s.fp_collapse,
        "Esc",
        Some(cm(Cm::Collapse)),
    )));
    if let Some(t) = shown(&state.player) {
        start.push(ft::title(&t.title, None, 420.0));
    }
    let end: Vec<Element<'a, Message>> = match cfg!(target_os = "macos") {
        true => Vec::new(),
        false => {
            let maximised = state.settings.window.maximized;
            vec![ft::captions(
                [
                    s.minimise,
                    if maximised { s.restore } else { s.maximise },
                    s.close_window,
                ],
                [
                    Some(Message::Chrome(Chrome::Caption(Caption::Minimise))),
                    Some(Message::Chrome(Chrome::Caption(Caption::Maximise))),
                    Some(Message::Chrome(Chrome::Caption(Caption::Close))),
                ],
            )]
        }
    };
    mouse_area(ft::top_bar(start, end))
        .on_press(Message::Chrome(Chrome::Caption(Caption::Drag))) // mouse only: moves the window
        .on_enter(cm(Cm::Over(region::TOP, true)))
        .on_exit(cm(Cm::Over(region::TOP, false)))
        .into()
}

/// `tab` is the one on show (the column or the sheet is open: the remembered panel flag).
fn shown_tab(state: &State, tab: crate::current::Tab) -> bool {
    state.current.tab == tab && state.settings.player.panel
}

/// The song controls card at the bottom, centred on the window whether or not the panel is open.
fn controls<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let pl = &state.player;
    let p = &state.settings.player;
    let w = super::player::words(s);
    let duration = pl.duration.unwrap_or(0.0) as f32;
    let position = pl.position as f32;
    // (the scrubber's own times at its ends; never mirrored)
    let seek = {
        let _ltr = dir::scope(false);
        Scrubber::new(duration, position)
            .on_seek(|t| Message::Player(Msg::Seek(t)))
            .full()
    };
    let mute_glyph = match (p.muted, p.volume()) {
        (true, _) | (_, 0) => Icon::VolumeX,
        _ => Icon::Volume2,
    };
    let volume = dir::row(vec![
        ft::action(Action::new(mute_glyph, w.mute, "M", Some(on(Press::Mute)))),
        slider::bare(
            0..=100,
            if p.muted { 0 } else { p.volume() },
            VOLUME_W,
            false,
            |x| on(Press::Volume(x)),
        ),
    ])
    .spacing(2)
    .align_y(Center);
    let transport = {
        let _ltr = dir::scope(false);
        let (label_play, label_pause) = (w.play, w.pause);
        let rep = repeat(pl);
        let rep_glyph = match rep {
            lucidra_kit::now_playing::Repeat::One => Icon::Repeat1,
            _ => Icon::Repeat,
        };
        dir::row(vec![
            ft::action(
                Action::new(Icon::Shuffle, w.shuffle, "Alt+S", Some(on(Press::Shuffle)))
                    .on(pl.queue.shuffle()),
            ),
            ft::action(Action::new(
                Icon::SkipBack,
                w.previous,
                "Ctrl+←",
                pl.has_previous().then(|| on(Press::Previous)),
            )),
            // (no visible tooltip: play / pause is familiar, design spec §1.4)
            container(lucidra_kit::float_player::play_button(
                pl.playing(),
                lucidra_kit::float_player::Words {
                    previous: w.previous,
                    play: label_play,
                    pause: label_pause,
                    next: w.next,
                    expand: s.fp_expand,
                    stop: s.fp_stop,
                },
                lucidra_kit::tokens::media::CONTROL_PRIMARY,
                lucidra_kit::tokens::media::ICON_PRIMARY,
                Some(on(Press::PlayPause)),
            ))
            .padding([0.0, 4.0])
            .into(),
            ft::action(Action::new(
                Icon::SkipForward,
                w.next,
                "Ctrl+→",
                Some(on(Press::Next)),
            )),
            ft::action(
                Action::new(rep_glyph, w.repeat, "Alt+R", Some(on(Press::Repeat)))
                    .on(rep != lucidra_kit::now_playing::Repeat::Off),
            ),
        ])
        .spacing(2)
        .align_y(Center)
    };
    let heart = shown(pl)
        .and_then(|t| state.library.favorite_at(&t.path))
        .map(|(_, on_now)| {
            let label = match on_now {
                true => s.m_remove_favorite,
                false => s.m_add_favorite,
            };
            let press = Some(on(Press::Favourite));
            ft::action(Action::new(Icon::Heart, label, "Ctrl+D", press).on(on_now))
        });
    let end = heart.into_iter().chain([
        // (the queue and info buttons switch the column's tabs; narrow: they open the sheet)
        ft::action(
            Action::new(
                Icon::ListMusic,
                s.up_next,
                "",
                Some(cm(Cm::ShowTab(crate::current::Tab::UpNext))),
            )
            .on(shown_tab(state, crate::current::Tab::UpNext)),
        ),
        ft::action(
            Action::new(
                Icon::Info,
                s.fp_info,
                "",
                Some(cm(Cm::ShowTab(crate::current::Tab::Info))),
            )
            .on(shown_tab(state, crate::current::Tab::Info)),
        ),
        ft::action(Action::new(
            Icon::ChevronDown,
            s.fp_collapse,
            "Ctrl+Shift+P",
            Some(cm(Cm::Collapse)),
        )),
        ft::bare(Action::new(
            Icon::Close,
            s.fp_stop,
            "",
            Some(cm(Cm::Press(lucidra_kit::float_player::Press::Stop))),
        )),
    ]);
    let end = dir::row(end.collect::<Vec<_>>()).spacing(2).align_y(Center);
    let row = dir::row(vec![
        container(volume).width(Fill).align_x(dir::start()).into(),
        transport.into(),
        container(end).width(Fill).align_x(dir::end()).into(),
    ])
    .align_y(Center)
    .height(super::video::TRANSPORT_H)
    .width(Fill);
    let card = chrome::surface(
        container(column![seek, row].width(Fill))
            .padding(Padding {
                top: super::video::PAD[0],
                right: super::video::PAD[1],
                bottom: super::video::PAD[2],
                left: super::video::PAD[1],
            })
            .width(Fill),
    );
    let card = mouse_area(card)
        .on_enter(cm(Cm::Over(region::CONTROLS, true)))
        .on_exit(cm(Cm::Over(region::CONTROLS, false)));
    super::video::bottom_of(state, card.into())
}
