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
use lucidra_kit::{glass, media, toast};

use super::surface::Surface;
use crate::app::{Message, State};
use crate::current::{Item, Msg, PANEL_W, Tab};
use crate::i18n::Strings;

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

/// The film's live picture for the card: the engine's surface (no second engine), the newest
/// frame as an image on the CPU renderer, or the goldens' still. Active A-B / loop chips overlay
/// in the top-start corner from the same `Video::abloop` state (AC-AB-4).
fn picture<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let v = &state.video;
    let base: Element<'a, Message> = match (&v.still, &v.frames) {
        (Some(h), _) => glass::contained(h.clone(), iced::Color::BLACK),
        (None, Some(_)) if super::surface::cpu_renderer() => match &v.cpu_frame {
            Some(h) => media::contain(h.clone()),
            None => Space::new().into(),
        },
        (None, Some(frames)) => shader(Surface {
            frames: frames.clone(),
        })
        .width(Fill)
        .height(Fill)
        .into(),
        _ => Space::new().into(),
    };
    if !v.abloop.has_ab() && !v.abloop.loop_file {
        return base;
    }
    let badge = media::chrome_dark(|| {
        container(lucidra_kit::dir::row(super::video::loop_chips(v, s)).spacing(4))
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
    let fraction = |pos: f64, dur: Option<f64>| match dur {
        Some(d) if d > 0.0 => (pos / d) as f32,
        _ => 0.0,
    };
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
                progress: fraction(pl.position, pl.duration),
                words: words(s),
                width: state.float_width(),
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
                byline: s.g_media,
                playing: v.playing(),
                siblings: (false, false),
                progress: fraction(v.position, v.duration),
                words: words(s),
                width: state.float_width(),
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
fn copy<'a>(g: &'a crate::current::Gone, s: &'static Strings) -> Element<'a, Message> {
    fp::float_player(
        FloatPlayer {
            size: g.size,
            art: g.art.clone(),
            picture: None,
            title: &g.title,
            byline: &g.byline,
            playing: g.playing,
            siblings: g.siblings,
            progress: g.progress,
            words: words(s),
            width: g.width,
        },
        on,
    )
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
                s.g_media,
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
    let drawn: Option<(Element<'a, Message>, f32)> = match live {
        Some(item) => Some((widget(state, item, s), state.current.rise_alpha())),
        None if exit.visible(state.now) => exit.value().map(|g| {
            (
                lucidra_kit::context_menu::inert(copy(g, s)),
                exit.alpha(state.now),
            )
        }),
        None => None,
    };
    if let Some((widget, alpha)) = drawn {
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
        let sized = container(lucidra_kit::fade::fade(alpha, pose, || widget))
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
                    bottom: (fp::INSET - state.current.offsets().0).max(0.0),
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
        layers.push(
            container(toast::with_action(
                &t.label,
                toast::Tone::Neutral,
                lucidra_kit::tokens::radius::WINDOW,
                s.fp_resume,
                Message::Current(Msg::Resume),
            ))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .align_bottom(Fill)
            .padding(Padding::ZERO.bottom(fp::INSET))
            .into(),
        );
    }
    (!layers.is_empty()).then(|| stack(layers).width(Fill).height(Fill).into())
}

/// The Up next / Info panel on the end side of an expanded view (AC-FP-8; RTL: the left), below
/// the top bar, `EDGE` from the window's edges: the Viewer's floating info panel, 340 wide.
pub fn panel_layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    use lucidra_kit::tokens::viewer as v;
    // (it fades in as it comes in, and out when it closes)
    let alpha = crate::fades::Fades::alpha(&state.fades.panel, state.settings.player.panel);
    container(crate::fades::faded(alpha, || panel(state, s)))
        .padding(lucidra_kit::dir::pad(Padding {
            top: v::TOP_BAR,
            // (coming in: a few px nearer the end edge while it enters)
            right: (v::EDGE - state.current.offsets().1).max(0.0),
            bottom: super::video::panel_bottom(state),
            left: 0.0,
        }))
        .width(Fill)
        .height(Fill)
        .align_x(lucidra_kit::dir::end())
        .into()
}

fn panel<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    use lucidra_kit::floating_toolbar::Action;
    use lucidra_kit::icon::Icon;
    use lucidra_kit::info_panel as info;
    let tab = state.current.tab;
    // (its thumb glides from one tab to the other, AC-ML-5)
    let tabs = crate::lively::inline(
        state,
        crate::lively::Pick::PlayerTab,
        &[(Tab::UpNext, s.up_next), (Tab::Info, s.fp_info)],
        tab,
        |t| Message::Current(Msg::Tab(t)),
    );
    let body: Element<'a, Message> = match (tab, state.current_item()) {
        (Tab::UpNext, Some(Item::Song)) => {
            super::player::queue_in_panel(&state.player, state.window_size.height, state.now, s)
        }
        (Tab::UpNext, _) => film_up_next(state),
        (Tab::Info, _) => lucidra_kit::scroll::scroll(
            iced::widget::column(info_rows(state, s))
                .spacing(lucidra_kit::scale::len(12.0))
                .padding(lucidra_kit::scale::len(16.0)),
        )
        .height(Fill)
        .into(),
    };
    let close = Action::new(
        Icon::Close,
        s.close,
        "Esc",
        Some(Message::Current(Msg::Panel)),
    );
    let panel = info::over_media_with(tabs, close, body, PANEL_W);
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

/// Up next for a film: the film itself, highlighted.
// ponytail: one row until the Player has a playlist (video spec out of scope 3).
fn film_up_next<'a>(state: &'a State) -> Element<'a, Message> {
    use lucidra_kit::text;
    use lucidra_kit::themes::c;
    use lucidra_kit::tokens::Role;
    let v = &state.video;
    let length = v
        .duration
        .map(|d| lucidra_kit::scrubber::timecode(d as f32, d as f32))
        .unwrap_or_default();
    let row = lucidra_kit::dir::row(vec![
        text::own(Role::ROW_TITLE, "\u{25B6}")
            .color(c().accent)
            .into(),
        container(text::own(Role::ROW_TITLE, v.title()).color(c().text))
            .width(Fill)
            .align_x(lucidra_kit::dir::start())
            .into(),
        text::own(Role::META, length)
            .font(text::mono(iced::font::Weight::Normal))
            .color(c().text_sub)
            .into(),
    ])
    .spacing(10)
    .align_y(iced::Center);
    container(container(row).padding([8.0, 10.0]).width(Fill).style(|_| {
        container::Style::default()
            .background(c().accent_soft)
            .border(iced::Border::default().rounded(8.0))
    }))
    .padding([8.0, 8.0])
    .width(Fill)
    .height(Fill)
    .into()
}

/// The Info tab: the file, its folder, its length and its format.
fn info_rows<'a>(state: &'a State, s: &'static Strings) -> Vec<Element<'a, Message>> {
    use lucidra_kit::info_panel as info;
    let (path, length, format) = match state.current_item() {
        Some(Item::Video) => {
            let v = &state.video;
            let mut format: Vec<String> = Vec::new();
            if let Some(ext) = v.path.as_deref().and_then(|p| p.extension()) {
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
            (v.path.clone(), v.duration, format.join(" · "))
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
        if let Some(d) = p.parent() {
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
