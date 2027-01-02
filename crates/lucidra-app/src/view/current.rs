// SPDX-License-Identifier: GPL-3.0-or-later
//! The floating player's layer over the content card (docs/specs/floating-player.md AC-FP-2..6):
//! the pill (a song) or the picture card (a film) at the remembered bottom corner, 16 px in;
//! while it is dragged, a transparent layer follows the pointer; the 4 s Resume toast after ×.
//! Pure: a function of `State`.
use iced::widget::{Space, container, mouse_area, shader, stack};
use iced::{Element, Fill, Length, Padding};
use lucidra_core::settings::Corner;
use lucidra_kit::fade::Shift;
use lucidra_kit::float_player::{self as fp, FloatPlayer, Press, Words};
use lucidra_kit::scrubber::{Hover, Scrubber};
use lucidra_kit::{glass, media, toast};

use super::surface::Surface;
use crate::app::{Message, State};
use crate::current::{Film, Item, Msg, PANEL_W, Tab};
use crate::i18n::Strings;
use crate::{player, video};

/// The sheet's most height, as a share of the window's.
const SHEET_SHARE: f32 = 0.6;

fn on(press: Press) -> Message {
    Message::Current(Msg::Press(press))
}

fn words(s: &'static Strings) -> Words {
    Words {
        previous: s.w_previous,
        play: s.w_play,
        pause: s.w_pause,
        next: s.w_next,
        expand: s.fp_expand,
        stop: s.fp_stop,
    }
}

/// The floating player's thin scrubber (AC-FG-2): the Player's own seek messages. A song seeks
/// at once (`player::Msg::Seek`); a film seeks to keyframes while the drag moves and exactly on
/// release (`video::Msg::Seek` / `SeekDone`, as on the expanded Player's bar). The timecode
/// shows while the pointer is over the rail or a drag holds it (`hover`).
fn scrub<'a>(state: &'a State, item: Item) -> Scrubber<'a, Message> {
    let hover = |at: Option<f32>| {
        at.map(|at| Hover {
            at,
            chapter: None,
            thumb: None,
        })
    };
    match item {
        Item::Song => {
            let pl = &state.player;
            let s = Scrubber::new(pl.duration.unwrap_or(0.0) as f32, pl.position as f32)
                .on_seek(|t| Message::Player(player::Msg::Seek(t)))
                .on_hover(|t| Message::Player(player::Msg::Hover(t)));
            match hover(pl.hover) {
                Some(h) => s.hover(h),
                None => s,
            }
        }
        Item::Video => {
            let v = &state.video;
            let d = match (v.failure.is_some(), v.duration) {
                (false, Some(d)) => d as f32,
                _ => 0.0,
            };
            let s = Scrubber::new(d, v.position as f32)
                .dragging(v.scrubbing)
                .on_seek(|t| Message::Video(video::Msg::Seek(t)))
                .on_release(|t| Message::Video(video::Msg::SeekDone(t)))
                .on_hover(|t| Message::Video(video::Msg::Hover(t)));
            match hover(v.hover) {
                Some(h) => s.hover(h),
                None => s,
            }
        }
    }
}

/// The engine's frames in the card, rounded.
fn surface<'a>(frames: &std::sync::Arc<lucidra_player::Frames>) -> Element<'a, Message> {
    shader(Surface {
        radius: fp::picture_radius(),
        frames: frames.clone(),
    })
    .width(Fill)
    .height(Fill)
    .into()
}

/// The film's live picture for the card: the engine's surface (no second engine), the newest
/// frame as an image on the CPU renderer, or the goldens' still. Active A-B / loop chips overlay
/// in the top-start corner from the same `Video::abloop` state (AC-AB-4).
fn picture<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let v = &state.video;
    if v.cast.active() {
        return super::video_cast::small(v);
    }
    let base: Element<'a, Message> = match (&v.still, &v.frames) {
        (Some(h), _) => glass::contained_round(h.clone(), iced::Color::BLACK, fp::picture_radius()),
        (None, Some(_)) if super::surface::cpu_renderer() => match &v.cpu_frame {
            Some(h) => media::contain_round(h.clone(), fp::picture_radius()),
            None => Space::new().into(),
        },
        // (rounded by the surface itself: a container's corners do not cut what the GPU draws)
        (None, Some(frames)) => surface(frames),
        _ => Space::new().into(),
    };
    if !v.abloop.has_ab() && !v.abloop.loop_file {
        return base;
    }
    let badge = media::chrome_dark(|| {
        container(lucidra_kit::dir::row(super::video_bar::loop_chips(v, s)).spacing(4))
            .padding(8)
            .width(Fill)
            .height(Fill)
            .align_x(lucidra_kit::dir::start())
            .align_y(iced::alignment::Vertical::Top)
            .into()
    });
    stack![base, badge].width(Fill).height(Fill).into()
}

/// The floating player itself, for the item shown.
fn widget<'a>(state: &'a State, item: Item, s: &'static Strings) -> Element<'a, Message> {
    let p = match item {
        Item::Song => {
            let pl = &state.player;
            let t = pl.current().or_else(|| pl.queue.get(0));
            FloatPlayer {
                size: fp::Size::Pill,
                art: t.and_then(|t| crate::covers::of_track(pl, t)).cloned(),
                picture: None,
                title: t.map_or("", |t| t.title.as_str()),
                byline: t.and_then(|t| t.artist()).unwrap_or(s.unknown_artist),
                playing: pl.playing(),
                siblings: (pl.has_previous(), true),
                scrub: scrub(state, item),
                words: words(s),
                width: state.float_width(),
                picture_h: fp::picture_height(state.float_width()),
                close: 0.0,
            }
        }
        Item::Video => {
            let v = &state.video;
            FloatPlayer {
                size: fp::Size::Card,
                art: None,
                picture: Some(picture(state, s)),
                title: v
                    .path
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .and_then(|n| n.to_str())
                    .unwrap_or(""),
                byline: film_from(state, s),
                playing: v.playing(),
                siblings: (false, false),
                scrub: scrub(state, item),
                words: words(s),
                width: state.float_width(),
                picture_h: state.float_card().picture,
                close: state.fades.float_close.alpha(),
            }
        }
    };
    // (flow 7 §3.9: the transport, and Go to Now playing)
    lucidra_kit::context_menu::area(fp::float_player(p, on), false, |at, key| {
        Message::Ctx(crate::context::Msg::Open(
            crate::context::Place::FloatPlayer,
            at,
            key,
        ))
    })
}

/// The floating player as it was when it went (a drawn copy: no transport answers).
fn copy<'a>(
    state: &'a State,
    g: &'a crate::current::Gone,
    s: &'static Strings,
) -> Element<'a, Message> {
    // the film's last picture stays in its place. (One surface a window: not while the Player
    // draws its own.)
    let film = g.film.as_ref().filter(|_| !state.video.covers());
    let picture = film.map(|film| match film {
        Film::Still(h) => {
            glass::contained_round(h.clone(), iced::Color::BLACK, fp::picture_radius())
        }
        Film::Live(frames) => surface(frames),
    });
    fp::float_player(
        FloatPlayer {
            size: g.size,
            art: g.art.clone(),
            picture,
            title: &g.title,
            byline: &g.byline,
            playing: g.playing,
            siblings: g.siblings,
            scrub: Scrubber::new(1.0, g.progress),
            words: words(s),
            width: g.width,
            picture_h: g.picture_h,
            // (the ✕ that was pressed leaves with the rest)
            close: state.fades.float_close.alpha(),
        },
        on,
    )
}

/// The line under a film's name: its server or a link's address, else what it is.
fn film_from<'a>(state: &'a State, s: &'static Strings) -> &'a str {
    let v = &state.video;
    if let Some(server) = v.path.as_deref().and_then(|p| state.server_name(p)) {
        return server;
    }
    match v
        .path
        .as_deref()
        .filter(|_| v.online())
        .and_then(|p| p.to_str())
    {
        Some(link) => lucidra_core::film::link_host(link),
        None => s.g_media,
    }
}

/// What the floating player shows now, borrowed: kept for its exit by `Current::follow_look`.
pub fn look<'a>(state: &'a State, item: Item, s: &'static Strings) -> crate::current::Look<'a> {
    let pl = &state.player;
    let (art, title, byline, playing, siblings, progress) = match item {
        Item::Song => {
            let t = pl.current().or_else(|| pl.queue.get(0));
            (
                t.and_then(|t| crate::covers::of_track(pl, t)),
                t.map_or("", |t| t.title.as_str()),
                t.and_then(|t| t.artist()).unwrap_or(s.unknown_artist),
                pl.playing(),
                (pl.has_previous(), true),
                match pl.duration {
                    Some(d) if d > 0.0 => (pl.position / d) as f32,
                    _ => 0.0,
                },
            )
        }
        Item::Video => {
            let v = &state.video;
            (
                None,
                v.path
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .and_then(|n| n.to_str())
                    .unwrap_or(""),
                film_from(state, s),
                v.playing(),
                (false, false),
                match v.duration {
                    Some(d) if d > 0.0 => (v.position / d) as f32,
                    _ => 0.0,
                },
            )
        }
    };
    crate::current::Look {
        size: item.size(),
        art,
        title,
        byline,
        playing,
        siblings,
        progress,
        width: state.float_width(),
        picture_h: match item {
            Item::Video => state.float_card().picture,
            Item::Song => 0.0,
        },
        film: match (item, &state.video.still, &state.video.frames) {
            (Item::Song, ..) => None,
            (Item::Video, Some(h), _) => Some(Film::Still(h.clone())),
            (Item::Video, None, frames) => frames.clone().map(Film::Live),
        },
    }
}

/// What the floating player shows now, to be kept for its exit.
pub fn gone(state: &State, item: Item, s: &'static Strings) -> crate::current::Gone {
    look(state, item, s).own()
}

/// The layer over the content card: the floating player at its corner (or following a drag),
/// the Resume toast. `None` when there is nothing to show.
pub fn layer<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();
    let live = state.float_shown();
    // the widget, or (it just went: × stopped it, a stage or the Viewer covered it) the copy of
    // how it was, fading out and taking no press (`Appear` exit, AC-ML-5)
    let exit = &state.current.exit;
    let alpha = match live {
        Some(_) => Some(state.current.rise_alpha()),
        None => exit.visible(state.now).then(|| exit.alpha(state.now)),
    };
    // (built inside the fade: its words, icons and pictures take their opacity as they are made;
    // built before it, the title and the art stood there solid until the last frame, owner
    // 2027-01-01)
    let build = || match (live, exit.value()) {
        (Some(item), _) => widget(state, item, s),
        (None, Some(g)) => lucidra_kit::context_menu::inert(copy(state, g, s)),
        (None, None) => Space::new().into(),
    };
    if let Some(alpha) = alpha {
        let end = state.settings.player.corner == Corner::End;
        let x = fp::corner_x(end);
        let right = x == iced::alignment::Horizontal::Right;
        // a drag moves it with the pointer, within the card (it snaps on release)
        let dx = state.current.drag.map_or(0.0, |d| d.dx());
        let room = (state.content_width() - state.float_width() - 2.0 * fp::INSET).max(0.0);
        // (settling into its corner after a drop: still this far to the right of its place)
        let dock = state.current.dock.get(0, state.now);
        let (left_pad, right_pad) = match right {
            true => {
                let shift = (-dx).clamp(0.0, room);
                (0.0, fp::INSET + shift)
            }
            false => {
                let shift = dx.clamp(0.0, room);
                (fp::INSET + shift, 0.0)
            }
        };
        // (rising in, or leaving: a fade; picked up by a drag: it grows a little; a pill that
        // turns into a card grows upward, its height gliding. The wrappers are always there, so
        // the tree keeps its shape between moving and rest.)
        let pose = Shift {
            scale: state.current.lift_at(state.now),
            ..Shift::NONE
        }
        .centred();
        let growing = lucidra_kit::motion::Moving::moving(&state.current.card_h, state.now);
        let height = match growing {
            true => Length::Fixed(state.current.card_h.get(0, state.now).max(0.0)),
            false => Length::Shrink,
        };
        let sized = container(lucidra_kit::fade::fade(alpha, pose, build))
            .height(height)
            .align_y(iced::alignment::Vertical::Bottom)
            .clip(growing);
        layers.push(
            container(sized)
                .width(Fill)
                .height(Fill)
                .align_x(x)
                .align_bottom(Fill)
                .padding(Padding {
                    top: 0.0,
                    // (rising in: a few px lower while it enters)
                    // ponytail: the padding stops at 0 while the spring overshoots, so the pill
                    // does not rise past its rest line; let it overshoot with a negative offset
                    // (`Float`/pin) when that is wanted.
                    bottom: (fp::INSET - state.current.rise_px()).max(0.0),
                    left: (left_pad + dock).max(0.0),
                    right: (right_pad - dock).max(0.0),
                })
                .into(),
        );
        if state.current.drag.is_some() {
            layers.push(
                mouse_area(Space::new().width(Fill).height(Fill))
                    .on_move(|p| Message::Current(Msg::Dragged(p)))
                    // (the release is the app's: `app::drag_event` hears it anywhere)
                    .into(),
            );
        }
    }
    if let Some(t) = &state.current.toast {
        let corner = lucidra_kit::tokens::radius::WINDOW;
        let act = match &t.what {
            crate::current::Stopped::Nothing => None,
            crate::current::Stopped::Wrote(_) => Some(s.act_show),
            _ => Some(s.fp_resume),
        };
        let words = match act {
            Some(act) => toast::with_action(
                &t.label,
                toast::Tone::Neutral,
                corner,
                act,
                Message::Current(Msg::Resume),
            ),
            None => toast::toast(t.label.as_str(), toast::Tone::Error, corner),
        };
        layers.push(
            container(words)
                .width(Fill)
                .height(Fill)
                .center_x(Fill)
                .align_bottom(Fill)
                .padding(Padding::ZERO.bottom(fp::INSET))
                .into(),
        );
    }
    // (glass over the library: the layer frosts a snapshot of the window, retaken when the page
    // under it moves; AC-FG-1. Over the CPU renderer, Reduce transparency and a software
    // adapter it is the flat translucent face as before)
    (!layers.is_empty()).then(|| {
        // (the band the card can lie in: its height, its inset and the blur's reach, across the
        // window: both bottom corners, a drag between them)
        let band = (state.float_card().height().max(fp::CARD_H) + fp::INSET + 48.0)
            .min(state.window_size.height);
        let region = iced::Rectangle::new(
            iced::Point::new(0.0, state.window_size.height - band),
            iced::Size::new(state.window_size.width, band),
        );
        glass::live(
            state.window_size,
            region,
            backdrop_stamp(state),
            stack(layers).width(Fill).height(Fill),
        )
    })
}

/// The bars and toasts at the window's foot (the selection's, the Trash's, Undo) on the same glass
/// as the floating player: without a snapshot behind it `chrome` draws its flat face, so the page
/// showed through them unblurred (owner 2026-12-23). One snapshot for them all; none (and nothing
/// to capture) while there is no bar.
pub(crate) fn frosted_foot<'a>(
    state: &'a State,
    bars: Element<'a, Message>,
) -> Element<'a, Message> {
    use std::hash::{Hash, Hasher};
    let trash = state.trash.open && (state.trash.sel.active() || state.trash.note.is_some());
    let any = state.select.active() || state.undo.live() || state.trash_failed.is_some() || trash;
    // (a film under it is not in a snapshot, and Saver has no glass: the flat face)
    if !any || state.video.covers() || state.activity.saver {
        return bars;
    }
    // (what the page draws for the selection lies under the glass too)
    let mut h = std::collections::hash_map::DefaultHasher::new();
    backdrop_stamp(state).hash(&mut h);
    (state.select.rev(), state.trash.sel.rev()).hash(&mut h);
    (state.viewer.shown, state.card.is_some()).hash(&mut h);
    if state.viewer.shown {
        state.viewer.look().hash(&mut h);
        (state.settings.viewer.info, state.viewer.chrome).hash(&mut h);
    }
    // (tall enough for the Undo list open over the Viewer's toolbar; a snapshot is cropped to it.
    // As tall while the stack is folded: unfolding it then needs no other snapshot, which the
    // retake gap would hold back while the toasts already slide out over the old band)
    let stacked = state.undo.len() > 1;
    stacked.hash(&mut h);
    let tall = if stacked { 480.0 } else { 200.0 };
    let band = f32::min(tall, state.window_size.height);
    let region = iced::Rectangle::new(
        iced::Point::new(0.0, state.window_size.height - band),
        iced::Size::new(state.window_size.width, band),
    );
    glass::live(state.window_size, region, h.finish(), bars)
}

/// A fingerprint of what lies behind the floating player: the page and its scroll, the thumbnails
/// that arrived, the theme, the window, and (while anything animates) the frame. The glass's
/// snapshot is retaken when it changes (`glass::live`).
pub(crate) fn backdrop_stamp(state: &State) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    page_stamp(state).hash(&mut h);
    if state.moving_behind() {
        state.now.hash(&mut h);
    }
    h.finish()
}

/// The still part of [`backdrop_stamp`]: the page and its scroll, the thumbnails that arrived,
/// the theme and the window. The one fingerprint of "what lies behind a floating card" for every
/// card on glass over a page (the floating player, the Music filters' checklists).
pub fn page_stamp(state: &State) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let lib = &state.library;
    (state.route(), state.searching(), lib.generation).hash(&mut h);
    lib.thumbs.len().hash(&mut h);
    // (the scroll offsets of every grid, in no particular order: summed)
    lib.scroll
        .values()
        .map(|(y, ..)| u64::from(y.to_bits()))
        .fold(lib.songs_scroll.0.to_bits().into(), u64::wrapping_add)
        .hash(&mut h);
    let (w, hgt) = (state.window_size.width, state.window_size.height);
    (w.to_bits(), hgt.to_bits()).hash(&mut h);
    let c = lucidra_kit::themes::c();
    (c.bg.r.to_bits(), c.bg.g.to_bits(), c.accent.r.to_bits()).hash(&mut h);
    h.finish()
}

/// The Up next / Info panel on the end side of an expanded view (AC-FP-8; RTL: the left), below
/// the top bar, `EDGE` from the window's edges: the Viewer's floating info panel, 340 wide.
pub fn panel_layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    use lucidra_kit::tokens::viewer as v;
    // (it fades in as it comes in, and out when it closes)
    let alpha = crate::fades::Fades::alpha(&state.fades.panel, state.settings.player.panel);
    let (top, bottom) = (v::TOP_BAR, super::video::panel_bottom(state));
    // (coming in from the end edge, as the Viewer's: only its drawing moves. It was moved by its
    // padding, which stops at the window's edge: it stood there, then jumped; owner 2026-12-23)
    let shift = panel_shift(state);
    let body = crate::fades::layer(alpha, shift, || panel(state, s))
        .unwrap_or_else(|| iced::widget::Space::new().into());
    let layer = container(body)
        .padding(lucidra_kit::dir::pad(Padding {
            top,
            right: v::EDGE,
            bottom,
            left: 0.0,
        }))
        .width(Fill)
        .height(Fill)
        .align_x(lucidra_kit::dir::end());
    match narrow_sheet(state) {
        // a sheet above the bar, across the window, at most this much of its height (AC-NV-5)
        true => layer
            .padding(lucidra_kit::dir::pad(Padding {
                top: (state.window_size.height - bottom - SHEET_SHARE * state.window_size.height)
                    .max(top),
                right: v::EDGE,
                bottom,
                left: v::EDGE,
            }))
            .into(),
        false => layer.into(),
    }
}

/// How far the panel is still from its place, drawn.
pub fn panel_shift(state: &State) -> lucidra_kit::fade::Shift {
    let enter = lucidra_kit::motion::PANEL_ENTER;
    lucidra_kit::anim::from_end(state.fades.panel.shift(enter, iced::Point::ORIGIN))
}

/// A film's Player under 800 px: its list is a sheet above the bar, not a side panel.
fn narrow_sheet(state: &State) -> bool {
    state.video.covers() && state.video.narrow()
}

/// The panel's width: the side panel's, or the sheet's (the window less its two edges).
fn panel_w(state: &State) -> f32 {
    match narrow_sheet(state) {
        true => (state.window_size.width - 2.0 * lucidra_kit::tokens::viewer::EDGE).max(0.0),
        false => PANEL_W,
    }
}

/// The Up next / Info tabs (its thumb glides from one tab to the other, AC-ML-5).
fn tabs_of<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    crate::lively::inline(
        state,
        crate::lively::Pick::PlayerTab,
        &[(Tab::UpNext, s.up_next), (Tab::Info, s.fp_info)],
        state.current.tab,
        |t| Message::Current(Msg::Tab(t)),
    )
}

/// What the open tab holds.
fn body_of<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    match (state.current.tab, state.current_item()) {
        (Tab::UpNext, Some(Item::Song)) => {
            super::player::queue_in_panel(&state.player, state.window_size.height, state.now, s)
        }
        (Tab::UpNext, _) => super::film_list::up_next(state, s),
        (Tab::Info, _) => lucidra_kit::scroll::scroll(
            iced::widget::column(info_rows(state, s))
                .spacing(lucidra_kit::scale::len(12.0))
                .padding(lucidra_kit::scale::len(16.0)),
        )
        .height(Fill)
        .into(),
    }
}

/// The room the removed tab pill took.
const TAB_ROOM: f32 = 33.0;

/// The song view's column (owner, 2026-12-15, boards `SongView-Approved-M12-*`): the tabs, then
/// the open tab, inside the layout beside the cover.
pub fn column<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    iced::widget::column![
        // (no tab pill: the bar's queue and info buttons switch the tab; its room is kept so the
        // content stays where it was)
        iced::widget::Space::new().height(TAB_ROOM + 10.0),
        body_of(state, s),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

fn panel<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    use lucidra_kit::floating_toolbar::Action;
    use lucidra_kit::icon::Icon;
    use lucidra_kit::info_panel as info;
    let (tabs, body) = (tabs_of(state, s), body_of(state, s));
    let close = Action::new(
        Icon::Close,
        s.close,
        "Esc",
        Some(Message::Current(Msg::Panel)),
    );
    let panel = info::over_media_with(tabs, close, body, panel_w(state));
    // (the pointer over the panel keeps the chrome: it never hides while the panel is open)
    mouse_area(panel)
        .on_enter(Message::Current(Msg::Over(
            crate::current::region::FLOAT,
            true,
        )))
        .on_exit(Message::Current(Msg::Over(
            crate::current::region::FLOAT,
            false,
        )))
        .into()
}

/// The Info tab: the file, its folder, its length and its format.
fn info_rows<'a>(state: &'a State, s: &'static Strings) -> Vec<Element<'a, Message>> {
    use lucidra_kit::info_panel as info;
    if state.current_item() != Some(Item::Video) {
        return song_info_rows(state, s);
    }
    let (path, length, format) = match state.current_item() {
        Some(Item::Video) => {
            let v = &state.video;
            let mut format: Vec<String> = Vec::new();
            if let Some(ext) =
                (v.path.as_deref().filter(|_| !v.online())).and_then(|p| p.extension())
            {
                format.push(ext.to_string_lossy().to_uppercase());
            }
            if let Some(c) = v
                .tracks_of(lucidra_player::TrackKind::Video)
                .find(|t| t.selected)
                .and_then(|t| t.codec.clone())
            {
                format.push(c);
            }
            if let Some((w, h)) = v.frames.as_ref().map(|f| f.video()).filter(|d| d.0 > 0) {
                format.push(format!("{w} × {h}"));
            }
            // (a link's own words can hold a password: its name alone)
            let path = match v.online() {
                true => Some(std::path::PathBuf::from(v.title())),
                false => v.path.clone(),
            };
            (path, v.duration, format.join(" · "))
        }
        _ => {
            let pl = &state.player;
            let t = super::player::shown(pl);
            let format = t
                .map(|t| {
                    super::player::details(state, t, s)
                        .into_iter()
                        .filter_map(|d| match d {
                            lucidra_kit::waveform::Detail::Text(x) => Some(x),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
                .unwrap_or_default();
            (t.map(|t| t.path.clone()), pl.duration, format)
        }
    };
    let mut rows = Vec::new();
    if let Some(p) = &path {
        if let Some(n) = p.file_name() {
            rows.push(info::row(
                s.fp_file,
                info::value(n.to_string_lossy(), false),
            ));
        }
        if let Some(d) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
            rows.push(info::row(
                s.fp_folder,
                info::value(d.to_string_lossy(), true),
            ));
        }
    }
    if let Some(d) = length.filter(|d| *d > 0.0) {
        rows.push(info::row(
            s.fp_length,
            info::value(lucidra_kit::scrubber::timecode(d as f32, d as f32), true),
        ));
    }
    if !format.is_empty() {
        rows.push(info::row(s.fp_format, info::value(format, true)));
    }
    vec![info::section(s.sec_file, rows)]
}

/// The song's Info tab (boards `SongView-Approved-M12-Info`): FILE (name, folder), AUDIO (length,
/// format line), TAGS (artist, album, year), then "Show in folder" and "Copy path". Only what the
/// app already knows: a row it has no value for is left out (no size, date added, genre or plays:
/// none is read today).
fn song_info_rows<'a>(state: &'a State, s: &'static Strings) -> Vec<Element<'a, Message>> {
    use lucidra_kit::button::{Kind, button, label};
    use lucidra_kit::info_panel as info;
    let pl = &state.player;
    let Some(t) = super::player::shown(pl) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut file = Vec::new();
    if let Some(n) = t.path.file_name() {
        file.push(info::row(
            s.fp_file,
            info::value(n.to_string_lossy(), false),
        ));
    }
    if let Some(d) = t.path.parent() {
        file.push(info::row(
            s.fp_folder,
            info::value(d.to_string_lossy(), true),
        ));
    }
    out.push(info::section(s.sec_file, file));
    let mut audio = Vec::new();
    if let Some(d) = pl.duration.filter(|d| *d > 0.0) {
        audio.push(info::row(
            s.fp_length,
            info::value(lucidra_kit::scrubber::timecode(d as f32, d as f32), true),
        ));
    }
    let format = super::player::details(state, t, s)
        .into_iter()
        .filter_map(|d| match d {
            lucidra_kit::waveform::Detail::Text(x) => Some(x),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" · ");
    if !format.is_empty() {
        audio.push(info::row(s.fp_format, info::value(format, true)));
    }
    if !audio.is_empty() {
        out.push(info::section(s.sec_audio, audio));
    }
    let mut tags = Vec::new();
    if let Some(a) = t.artist() {
        tags.push(info::row(s.mu_artist, info::value(a, false)));
    }
    if let Some(a) = t.album() {
        tags.push(info::row(s.mu_album, info::value(a, false)));
    }
    if let Some(y) = &t.year {
        tags.push(info::row(s.mf_year, info::value(y.clone(), true)));
    }
    if !tags.is_empty() {
        out.push(info::section(s.sec_tags, tags));
    }
    let link = |words: &'static str, msg: Msg| {
        button(label(words), Kind::Quiet, Some(Message::Current(msg)))
    };
    out.push(
        lucidra_kit::dir::row([
            link(s.v_show_folder, Msg::Reveal),
            link(s.v_copy_path, Msg::CopyPath),
        ])
        .spacing(16)
        .into(),
    );
    out
}
