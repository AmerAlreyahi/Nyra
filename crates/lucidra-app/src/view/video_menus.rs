// SPDX-License-Identifier: GPL-3.0-or-later
//! The Player's menus: subtitles and playback settings, opening upward from their buttons, and the pages
//! behind their rows (docs/specs/player-features.md, `design/canvas/player-v04`). A page has its name and a
//! way back at its top; what it changes is seen or heard at once, so it stays open. Pure: a function of
//! `State`.
use iced::widget::{Space, button as raw, container, mouse_area};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_core::film::{BANDS, GAIN_MAX, Preset, Shape, Speakers, SubColour, SubStyle};
use lucidra_core::settings_v02::SubSize;
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::icon::Icon;
use lucidra_kit::media;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{button, chrome, dir, focus, option_list, segmented, slider, text, tooltip};
use lucidra_player::{Track, TrackKind, VideoSize};

use super::video::{CARD_H, EDGE, MENU_GAP, TOP_ROOM, geometry};
use super::video_bar;
use super::video_zoom::size_label;
use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::video::abloop::Action as AbAction;
use crate::video::disc::Act;
use crate::video::{Cut, Knob, Menu, Msg, Rec, SPEEDS, Tune, Video, region};

/// The menus' width (the equaliser's ten bands need more); their distance from the window's edge where they
/// step aside for the subtitle; half a long subtitle line; a value's room at the end of its row.
pub(super) const MENU_W: f32 = 320.0;
const EQUALISER_W: f32 = 420.0;
const MENU_EDGE: f32 = 24.0;
const SUBTITLE_HALF: f32 = 260.0;
const VALUE_ROOM: f32 = 130.0;
/// A track over the menu's whole width; a slider between its name and its figure.
const ACROSS: f32 = MENU_W - 40.0;
const KNOB_W: f32 = 140.0;
const BAND_H: f32 = 140.0;

type Row<'a> = Element<'a, Message>;

fn vm(m: Msg) -> Message {
    Message::Video(m)
}

fn tune(t: Tune) -> Message {
    vm(Msg::Tune(t))
}

/// A menu row that is a control of its own: its name, then `control` at the end.
pub(super) fn control_row<'a>(name: &'a str, control: Row<'a>) -> Row<'a> {
    dir::row(vec![
        container(text::text(Role::MENU, name))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        control,
    ])
    .align_y(Center)
    .height(44)
    .padding([0.0, 10.0])
    .into()
}

/// `name`, then − `value` + ; a press sends `on(more)`.
fn step_row<'a>(name: &'a str, value: String, on: fn(bool) -> Msg) -> Row<'a> {
    let control = {
        let _ltr = dir::scope(false);
        let step = |icon, more| ft::bare(Action::new(icon, "", "", Some(vm(on(more)))));
        dir::row(vec![
            step(Icon::Minus, false),
            container(text::own(Role::FIGURE, value))
                .center_x(56)
                .into(),
            step(Icon::Plus, true),
        ])
        .align_y(Center)
    };
    control_row(name, control.into())
}

/// "+0.5 s".
fn seconds(delay: f64) -> String {
    let sign = match delay {
        d if d > 0.0 => "+",
        d if d < 0.0 => "\u{2212}",
        _ => "",
    };
    format!("{sign}{:.1} s", delay.abs())
}

/// Choices side by side across the menu.
fn across<'a, T: Copy + PartialEq + 'a>(
    width: f32,
    options: &[(T, &'a str)],
    now: T,
    on: impl Fn(T) -> Message + 'a,
) -> Row<'a> {
    let pick = segmented::spread(width, options, now, now, 1.0, on);
    container(pick).padding([4.0, 10.0]).into()
}

fn switch_row<'a>(name: &'a str, s: &'static Strings, on: bool, msg: fn(bool) -> Tune) -> Row<'a> {
    let switch = segmented::boolean(name, [s.off, s.on], on, move |x| tune(msg(x)));
    control_row(name, container(switch).width(60).into())
}

/// A menu's caption row (`SECTION`, in `text_sub`).
fn caption<'a>(words: &'a str) -> Row<'a> {
    container(text::text(Role::SECTION, words).color(c().text_sub))
        .padding([6.0, 10.0])
        .height(28)
        .width(Fill)
        .align_x(dir::start())
        .into()
}

/// A line of small words under a row.
pub(super) fn note<'a>(words: &'a str) -> Row<'a> {
    container(text::sub(Role::META, words))
        .width(Fill)
        .align_x(dir::start())
        .padding(Padding {
            bottom: 8.0,
            left: 10.0,
            right: 10.0,
            top: 0.0,
        })
        .into()
}

/// A page's top: back to the page before it, its name, and what stands at the end.
pub(super) fn head<'a>(page: Menu, name: &'a str, end: Option<Row<'a>>) -> Row<'a> {
    let back = page.parent().map(|p| vm(Msg::Menu(p)));
    let mut items = vec![
        ft::bare(Action::new(Icon::ChevronLeft.directed(), "", "", back)),
        container(text::text(Role::ROW_TITLE, name))
            .width(Fill)
            .align_x(dir::start())
            .into(),
    ];
    items.extend(end);
    dir::row(items)
        .spacing(4)
        .align_y(Center)
        .height(40)
        .padding(dir::pad(Padding::ZERO.right(6.0)))
        .into()
}

fn reset<'a>(s: &'static Strings, t: Tune) -> Option<Row<'a>> {
    let label = button::label(s.p_reset);
    Some(button::button(label, button::Kind::Quiet, Some(tune(t))))
}

fn item<'a>(label: &'a str, current: bool, hint: Option<String>, msg: Msg) -> Row<'a> {
    option_list::floating_item(label, false, hint, false, current, vm(msg))
}

/// A row that opens a page: what is chosen there, and the way there.
fn page_row<'a>(label: &'a str, now: &str, page: Menu) -> Row<'a> {
    let role = Role::MENU;
    let now = text::cut(now, text::size(role), text::font(role), VALUE_ROOM);
    let arrow = if dir::rtl() { '‹' } else { '›' };
    let hint = format!("{now}  {arrow}");
    item(label, false, Some(hint), Msg::Menu(page))
}

fn tracks(v: &Video, kind: TrackKind) -> impl Iterator<Item = (&Track, &String)> {
    (v.tracks.iter().zip(&v.labels)).filter(move |(t, _)| t.kind == kind)
}

fn colour_name(colour: SubColour, s: &'static Strings) -> &'static str {
    match colour {
        SubColour::White => s.p_white,
        SubColour::Yellow => s.p_yellow,
        SubColour::Green => s.p_green,
        SubColour::Blue => s.p_blue,
    }
}

fn preset_name(preset: Preset, s: &'static Strings) -> &'static str {
    match preset {
        Preset::Flat => s.p_eq_flat,
        Preset::Bass => s.p_eq_bass,
        Preset::Voices => s.p_eq_voices,
        Preset::Film => s.p_eq_film,
        Preset::Night => s.p_eq_night,
        Preset::Own => s.p_eq_own,
    }
}

fn shape_name(shape: Shape, s: &'static Strings) -> &'static str {
    match shape {
        Shape::Auto => s.p_auto,
        shape => shape.ratio(),
    }
}

/// The subtitles' button: which, a second one, how they look, their timing.
fn subtitles<'a>(v: &'a Video, state: &State, s: &'static Strings) -> Vec<Row<'a>> {
    let mut rows = vec![
        caption(s.p_subtitles),
        item(
            s.off,
            !v.subtitles_on(),
            Some("C".into()),
            Msg::Subtitle(None),
        ),
    ];
    for (t, label) in tracks(v, TrackKind::Subtitle) {
        rows.push(item(label, t.selected, None, Msg::Subtitle(Some(t.id))));
    }
    rows.push(item(s.p_load_file, false, None, Msg::LoadSubtitle));
    rows.push(option_list::floating_separator());
    // (a TV shows one, its own way)
    if v.cast.active() {
        rows.push(step_row(s.p_delay, seconds(v.sub_delay), Msg::SubDelay));
        return rows;
    }
    if tracks(v, TrackKind::Subtitle).nth(1).is_some() {
        let now = v.second_label().unwrap_or(s.off);
        rows.push(page_row(s.p_second_sub, now, Menu::Second));
    }
    let colour = colour_name(state.settings.video.sub_style.colour, s);
    rows.push(page_row(s.p_sub_style, colour, Menu::SubStyle));
    rows.push(option_list::floating_separator());
    rows.push(step_row(s.p_delay, seconds(v.sub_delay), Msg::SubDelay));
    rows
}

fn second<'a>(v: &'a Video, s: &'static Strings) -> Vec<Row<'a>> {
    let pick = |id| Msg::Tune(Tune::Second(id));
    let mut rows = vec![
        head(Menu::Second, s.p_second_sub, None),
        item(s.off, v.second.is_none(), None, pick(None)),
    ];
    // (the first one's track cannot be shown twice)
    for (t, label) in tracks(v, TrackKind::Subtitle).filter(|(t, _)| !t.selected) {
        rows.push(item(label, v.second == Some(t.id), None, pick(Some(t.id))));
    }
    rows
}

fn sub_style<'a>(state: &State, s: &'static Strings) -> Vec<Row<'a>> {
    let now = state.settings.video.sub_style;
    let size = state.settings.video.sub_size;
    let size = segmented::inline(&film_look::SIZES, size, size, 1.0, |x| vm(Msg::SubSize(x)));
    let colours = film_look::colours(now, s);
    let either = |a: &'a str, b: &'a str, on: bool, to: fn(SubStyle, bool) -> SubStyle| {
        segmented::inline(&[(false, a), (true, b)], on, on, 1.0, move |x| {
            tune(Tune::Style(to(now, x)))
        })
    };
    let boxed = either(s.p_outline, s.p_box, now.boxed, |st, boxed| SubStyle {
        boxed,
        ..st
    });
    let top = either(s.p_bottom, s.p_top, now.top, |st, top| SubStyle {
        top,
        ..st
    });
    vec![
        head(Menu::SubStyle, s.p_sub_style, reset(s, Tune::PlainStyle)),
        control_row(s.p_size, size),
        control_row(s.p_colour, colours),
        control_row(s.p_behind, boxed),
        control_row(s.p_place, top),
    ]
}

/// The playback button: the speed, and the pages of the sound and the picture.
fn more<'a>(v: &'a Video, state: &'a State, s: &'static Strings) -> Vec<Row<'a>> {
    let speeds: Vec<(i32, &str)> = SPEEDS
        .iter()
        .map(|x| (x * 100.0).round() as i32)
        .zip(["0.5", "0.75", "1", "1.25", "1.5", "2"])
        .collect();
    let now = (v.speed * 100.0).round() as i32;
    let speed = {
        let _ltr = dir::scope(false);
        across(ACROSS, &speeds, now, |x| {
            vm(Msg::Speed(f64::from(x) / 100.0))
        })
    };
    let fine = |up| Msg::Tune(Tune::FineSpeed(up));
    let mut rows = vec![
        caption(s.p_speed),
        speed,
        step_row(s.p_fine_speed, format!("{:.2}×", v.speed), fine),
    ];
    if v.narrow() {
        // (what the narrow bar has no room for, AC-NV-5)
        rows.push(option_list::floating_separator());
        rows.push(
            container(video_bar::volume(state, s, true))
                .padding([2.0, 2.0])
                .into(),
        );
        rows.push(option_list::floating_item(
            s.up_next,
            false,
            None,
            false,
            false,
            Message::Current(crate::current::Msg::Panel),
        ));
    }
    rows.push(option_list::floating_separator());
    if let Some(d) = &v.disc.disc {
        let now = match v.disc.title {
            _ if v.disc.in_menu => s.d_menu.to_string(),
            Some(at) => (s.d_title_of)
                .replacen("{}", &(at + 1).to_string(), 1)
                .replacen("{}", &d.titles.len().to_string(), 1),
            None => String::new(),
        };
        rows.push(page_row(s.d_disc, &now, Menu::Disc));
        rows.push(option_list::floating_separator());
    }
    let track = tracks(v, TrackKind::Audio).find(|(t, _)| t.selected);
    rows.push(page_row(
        s.p_sound,
        track.map_or("", |(_, l)| l),
        Menu::Audio,
    ));
    // (a TV shows the film its own way: what is set here would change nothing there)
    let here = !v.cast.active();
    if here {
        let look = match v.look().plain() {
            true => s.p_normal,
            false => s.p_changed,
        };
        rows.push(page_row(s.p_picture, look, Menu::Picture));
        let size = match v.look().shape {
            Shape::Auto => size_label(v.size, s).to_string(),
            shape => format!("{} · {}", size_label(v.size, s), shape.ratio()),
        };
        rows.push(page_row(s.p_video_size, &size, Menu::VideoSize));
    }
    if v.markable() {
        let kept = match v.marks.list.len() {
            0 => String::new(),
            n => n.to_string(),
        };
        rows.push(page_row(s.p_marks, &kept, Menu::Marks));
    }
    rows.push(option_list::floating_separator());
    rows.push(item(
        s.p_ab_loop,
        v.abloop.has_ab(),
        Some("B".into()),
        Msg::AbLoop(AbAction::CycleAb),
    ));
    rows.push(item(
        s.p_loop_video,
        v.abloop.loop_file,
        Some("Shift+L".into()),
        Msg::AbLoop(AbAction::ToggleLoop),
    ));
    rows.push(item(s.p_on_top, v.on_top, Some("T".into()), Msg::OnTop));
    rows.push(option_list::floating_separator());
    if v.castable() {
        let tv = v.cast.tv().map_or(s.off, |tv| &tv.name);
        rows.push(page_row(s.tv_cast, tv, Menu::Cast));
    }
    if here {
        rows.push(item(
            s.p_save_picture,
            false,
            Some("Shift+S".into()),
            Msg::Tune(Tune::SavePicture),
        ));
    }
    // (the narrow bar has no room for its button)
    if v.recordable() && v.narrow() {
        let words = match v.rec.now() {
            Some(_) => s.rl_stop,
            None => s.rl_record,
        };
        rows.push(item(
            words,
            false,
            Some("Ctrl+R".into()),
            Msg::Rec(Rec::Toggle),
        ));
    }
    if here && v.local().is_some() {
        rows.push(item(
            s.cv_menu,
            false,
            Some("X".into()),
            Msg::Cut(Cut::Toggle),
        ));
    }
    rows.push(option_list::floating_item(
        s.shortcuts_title,
        false,
        Some("?".into()),
        false,
        false,
        Message::ToggleShortcuts,
    ));
    rows
}

fn sound<'a>(v: &'a Video, state: &'a State, s: &'static Strings) -> Vec<Row<'a>> {
    let mut rows = vec![head(Menu::Audio, s.p_sound, None)];
    for (t, label) in tracks(v, TrackKind::Audio) {
        rows.push(item(label, t.selected, None, Msg::Audio(Some(t.id))));
    }
    rows.push(item(s.p_load_sound, false, None, Msg::LoadSound));
    rows.push(option_list::floating_separator());
    let later = |on| Msg::Tune(Tune::SoundDelay(on));
    rows.push(step_row(s.p_delay, seconds(v.sound_delay()), later));
    // (the rest shapes the sound of this computer)
    if v.cast.active() {
        return rows;
    }
    let eq = state.settings.video.equaliser;
    let now = match eq.on {
        true => preset_name(eq.preset, s),
        false => s.off,
    };
    rows.push(page_row(s.p_equaliser, now, Menu::Equaliser));
    let sides = speakers_name(v.speakers(), s);
    rows.push(page_row(s.p_speakers, sides, Menu::Speakers));
    let out = v.output_label(&state.settings.video.audio_device);
    let out = if out.is_empty() { s.p_auto } else { out };
    rows.push(page_row(s.p_play_on, out, Menu::Output));
    rows.push(option_list::floating_separator());
    rows.push(switch_row(
        s.p_even,
        s,
        state.settings.video.even,
        Tune::Even,
    ));
    rows.push(note(s.p_even_d));
    rows
}

fn speakers_name(x: Speakers, s: &'static Strings) -> &'static str {
    match x {
        Speakers::Auto => s.p_auto,
        Speakers::Mono => s.p_spk_mono,
        Speakers::Left => s.p_spk_left,
        Speakers::Right => s.p_spk_right,
        Speakers::Swap => s.p_spk_swap,
    }
}

fn speakers<'a>(v: &Video, s: &'static Strings) -> Vec<Row<'a>> {
    let mut rows = vec![head(Menu::Speakers, s.p_speakers, None)];
    rows.extend(Speakers::ALL.map(|x| {
        let to = Msg::Tune(Tune::Speakers(x));
        item(speakers_name(x, s), v.speakers() == x, None, to)
    }));
    rows
}

fn output<'a>(v: &'a Video, state: &State, s: &'static Strings) -> Vec<Row<'a>> {
    let now = &state.settings.video.audio_device;
    let pick = |name: &str| Msg::Tune(Tune::Output(name.to_string()));
    let mut rows = vec![
        head(Menu::Output, s.p_play_on, None),
        item(s.p_out_system, now.is_empty(), None, pick("")),
    ];
    for (name, words) in &v.outputs {
        rows.push(item(words, now == name, None, pick(name)));
    }
    rows
}

fn equaliser<'a>(state: &State, s: &'static Strings) -> Vec<Row<'a>> {
    let eq = state.settings.video.equaliser;
    let switch = segmented::boolean(s.p_equaliser, [s.off, s.on], eq.on, |on| {
        tune(Tune::Equaliser(on))
    });
    vec![
        head(
            Menu::Equaliser,
            s.p_equaliser,
            Some(container(switch).width(60).into()),
        ),
        film_look::curve(state, s, EQUALISER_W - 40.0),
    ]
}

fn picture<'a>(v: &Video, state: &State, s: &'static Strings) -> Vec<Row<'a>> {
    let look = v.look();
    let knob = |name: &'a str, knob: Knob, now: i8| {
        let figure = match now {
            0 => "0".to_string(),
            n if n > 0 => format!("+{n}"),
            n => format!("\u{2212}{}", n.unsigned_abs()),
        };
        // (an isolated number: its sign stays before it in Arabic)
        let figure = format!("\u{2066}{figure}\u{2069}");
        let control = dir::row(vec![
            slider::centred(100, now, KNOB_W, move |to| tune(Tune::Knob(knob, to))),
            container(text::own(Role::FIGURE, figure).color(c().text_sub))
                .width(44)
                .align_x(dir::end())
                .into(),
        ])
        .align_y(Center);
        control_row(name, control.into())
    };
    vec![
        head(Menu::Picture, s.p_picture, reset(s, Tune::PlainLook)),
        knob(s.p_brightness, Knob::Brightness, look.brightness),
        knob(s.p_contrast, Knob::Contrast, look.contrast),
        knob(s.p_colour, Knob::Colour, look.colour),
        knob(s.p_gamma, Knob::Gamma, look.gamma),
        option_list::floating_separator(),
        switch_row(s.p_smooth, s, state.settings.video.smooth, Tune::Smooth),
        note(s.p_smooth_d),
    ]
}

fn size<'a>(v: &Video, s: &'static Strings) -> Vec<Row<'a>> {
    let sizes = [
        VideoSize::Fit,
        VideoSize::Fill,
        VideoSize::Stretch,
        VideoSize::Actual,
    ];
    let mut rows = vec![head(Menu::VideoSize, s.p_video_size, None)];
    // (rows, not a track: "Fill (crop)" is long in most languages)
    for size in sizes {
        rows.push(item(
            size_label(size, s),
            v.size == size,
            None,
            Msg::Size(size),
        ));
    }
    rows.push(option_list::floating_separator());
    rows.push(caption(s.p_shape));
    let shapes = Shape::ALL.map(|x| (x, shape_name(x, s)));
    rows.push(across(ACROSS, &shapes, v.look().shape, |x| {
        tune(Tune::Shape(x))
    }));
    rows.push(option_list::floating_separator());
    rows.push(turn_row(v, s));
    rows.push(note(s.p_turn_d));
    rows
}

/// The picture a quarter turn back or on, and how far it is turned.
fn turn_row<'a>(v: &Video, s: &'static Strings) -> Row<'a> {
    let control = {
        let _ltr = dir::scope(false);
        let to = |icon, clockwise| {
            let turn = tune(Tune::Turn(clockwise));
            ft::bare(Action::new(icon, "", "", Some(turn)))
        };
        let now = format!("{}°", u32::from(v.turn) * 90);
        dir::row(vec![
            to(Icon::RotateCcw, false),
            container(text::own(Role::FIGURE, now)).center_x(56).into(),
            to(Icon::RotateCw, true),
        ])
        .align_y(Center)
    };
    control_row(s.p_turn, control.into())
}

/// "Disc": its own menu, and its titles (docs/specs/discs.md).
fn disc<'a>(v: &'a Video, s: &'static Strings) -> Vec<Row<'a>> {
    let mut rows = vec![head(Menu::Disc, s.d_disc, None)];
    if v.disc.menu {
        rows.push(item(
            s.d_open_menu,
            false,
            Some("G".into()),
            Msg::Disc(Act::Menu),
        ));
    }
    if !v.disc.rows.is_empty() {
        rows.push(option_list::floating_separator());
        rows.push(caption(s.d_titles));
    }
    for (at, row) in v.disc.rows.iter().enumerate() {
        let now = v.disc.title == Some(at) && !v.disc.in_menu;
        let film = v.disc.is_film(at).then(|| s.d_film.to_string());
        rows.push(item(row, now, film, Msg::Disc(Act::Title(at))));
    }
    if !v.chapters.is_empty() {
        rows.push(option_list::floating_separator());
        rows.push(note(s.d_chapters));
    }
    rows
}

/// The open menu, upward from its button, its end edge on the button's end edge.
pub(super) fn menu_layer<'a>(
    menu: Menu,
    v: &'a Video,
    state: &'a State,
    s: &'static Strings,
) -> Element<'a, Message> {
    let window = state.window_size;
    let rows = move || match menu {
        Menu::Subtitles => subtitles(v, state, s),
        Menu::Second => second(v, s),
        Menu::Marks => super::video_marks::page(v, s),
        Menu::Copy => super::video_cut::sheet(v, state, s),
        Menu::Cast => super::video_cast::page(v, s),
        Menu::SubStyle => sub_style(state, s),
        Menu::More => more(v, state, s),
        Menu::Disc => disc(v, s),
        Menu::Audio => sound(v, state, s),
        Menu::Output => output(v, state, s),
        Menu::Speakers => speakers(v, s),
        Menu::Equaliser => equaliser(state, s),
        Menu::Picture => picture(v, state, s),
        Menu::VideoSize => size(v, s),
    };
    let width = match menu {
        Menu::Equaliser => EQUALISER_W,
        _ => MENU_W,
    };
    // a long list scrolls under the top bar (breaker 6: 18+ subtitle tracks ran off the window)
    // ("Save a copy" stands over the cutting bar, its last row clear)
    let (foot, end) = match menu {
        Menu::Copy => super::video_cut::sheet_place(window.width),
        _ => (EDGE + CARD_H + MENU_GAP, geometry(state).1),
    };
    let room = window.height - foot - TOP_ROOM;
    let list = media::chrome_dark(|| chrome::menu_scrolling(width, room.max(120.0), rows()));
    let list: Element<'a, Message> = mouse_area(list)
        // (a press between its controls is not one outside it)
        .on_press(vm(Msg::Over(region::MENU, true)))
        .on_enter(vm(Msg::Over(region::MENU, true)))
        .on_exit(vm(Msg::Over(region::MENU, false)))
        .into();
    // at the controls' end, or (where it would lie over the subtitle in the middle) nearer the
    // window's edge: a subtitle can be read while its timing and size are set
    let gap = end;
    let clear = window.width / 2.0 - gap - width >= SUBTITLE_HALF;
    let side = match clear {
        _ if menu == Menu::Copy => gap,
        true => gap.max(MENU_EDGE),
        false => gap.clamp(EDGE, MENU_EDGE),
    };
    let pad = dir::pad(Padding {
        right: side,
        bottom: foot,
        ..Padding::ZERO
    });
    // a press outside the menu closes it (the layer under it takes no other press)
    mouse_area(
        container(list)
            .width(Fill)
            .height(Fill)
            .align_x(dir::end())
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(pad),
    )
    .on_press(vm(Msg::CloseMenu))
    .into()
}

/// What the player's menus and Settings › Player both show (one look, one behaviour).
pub(super) mod film_look {
    use iced::widget::column;

    use super::*;

    pub const SIZES: [(SubSize, &str); 4] = [
        (SubSize::Small, "S"),
        (SubSize::Medium, "M"),
        (SubSize::Large, "L"),
        (SubSize::XLarge, "XL"),
    ];

    /// The subtitle colours to press.
    pub fn colours<'a>(now: SubStyle, s: &'static Strings) -> Row<'a> {
        let all = SubColour::ALL.map(|colour| {
            let to = SubStyle { colour, ..now };
            swatch(colour, now.colour == colour, colour_name(colour, s), to)
        });
        dir::row(Vec::from(all)).into()
    }

    /// A subtitle colour to press: its dot, ringed while it is the one.
    fn swatch<'a>(colour: SubColour, on: bool, name: &'a str, to: SubStyle) -> Row<'a> {
        const SIDE: f32 = 36.0;
        let [r, g, b] = colour.rgb();
        let dot = container(Space::new().width(20).height(20)).style(move |_| {
            container::Style::default()
                .background(iced::Color::from_rgb8(r, g, b))
                // (white on the light theme's white would not be seen)
                .border(
                    Border::default()
                        .rounded(10)
                        .width(1)
                        .color(iced::Color { a: 0.2, ..c().text }),
                )
        });
        let ring = container(dot).center(28).style(move |_| {
            let edge = Border::default().rounded(14);
            container::Style::default().border(match on {
                true => edge.width(2).color(c().accent),
                false => edge,
            })
        });
        let face = raw(container(ring).center(Fill))
            .width(SIDE)
            .height(SIDE)
            .padding(0)
            .style(|_, _| raw::Style::default());
        let stop = focus::press(face, SIDE / 2.0, Some(tune(Tune::Style(to))));
        tooltip::tip(stop, name, iced::widget::tooltip::Position::Top)
    }

    /// The equaliser's ready-made curves, `width` across, over its ten bands.
    pub fn curve<'a>(state: &State, s: &'static Strings, width: f32) -> Row<'a> {
        let eq = state.settings.video.equaliser;
        let presets = Preset::ALL.map(|p| (p, preset_name(p, s)));
        let bands: Vec<Row<'a>> = (BANDS.iter().zip(eq.gains()).enumerate())
            .map(|(i, (hz, gain))| {
                let name = match *hz {
                    hz if hz >= 1000 => format!("{}k", hz / 1000),
                    hz => hz.to_string(),
                };
                column![
                    slider::band(GAIN_MAX, gain, BAND_H, move |g| tune(Tune::Band(i, g))),
                    text::own(Role::META, name).color(c().text_sub),
                ]
                .spacing(8)
                .width(Fill)
                .align_x(Center)
                .into()
            })
            .collect();
        let bands = {
            // (low to high, left to right, as every equaliser)
            let _ltr = dir::scope(false);
            dir::row(bands).width(Fill)
        };

        column![
            across(width, &presets, eq.preset, |p| tune(Tune::Preset(p))),
            container(bands).width(width + 28.0).padding([12.0, 10.0]),
        ]
        .into()
    }
}
