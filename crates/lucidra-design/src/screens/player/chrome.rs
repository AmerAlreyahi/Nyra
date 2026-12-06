// SPDX-License-Identifier: GPL-3.0-or-later
//! The Player's shared pieces (spec §9, §10.2; `floating_toolbar.md` Player body): the stage
//! with the film frame, the top bar, the controls card (scrubber row + transport row), the
//! upward menus and the subtitle line. All chrome is built in `media::chrome_dark` (§9.4).
use iced::widget::{Space, column, container, image, stack};
use iced::{Center, Element, Fill, Length, Padding, Size};
use lucidra_kit::floating_toolbar::{self as ft, Action};
use lucidra_kit::icon::Icon;
use lucidra_kit::media::{self, Stage};
use lucidra_kit::scrubber::{Hover, Scrubber};
use lucidra_kit::tokens::{Role, media as m, radius, size};
use lucidra_kit::{dir, option_list, slider, text};

use crate::mock::{self, Scene, V1, V2, t};

/// Controls card: width = window − 2 × 24, at most 1200; 16 above the bottom edge.
pub const CARD_MAX: f32 = 1200.0;
pub const CARD_SIDE: f32 = 24.0;
pub const EDGE: f32 = 16.0;
/// Card padding [top, side, bottom] and its rows (32 scrubber, 56 transport): 96 tall.
const PAD: [f32; 3] = [8.0, 16.0, 0.0];
const TRANSPORT_H: f32 = 56.0;
pub const CARD_H: f32 = 96.0;
/// Between the buttons of a cluster.
const GAP: f32 = 2.0;
/// The volume slider beside its button.
const VOLUME_W: f32 = 72.0;
/// Between the card and a menu that opens above it.
const MENU_GAP: f32 = 8.0;

/// The film's aspect.
pub const FILM: f32 = 16.0 / 9.0;

/// What the controls card shows.
#[derive(Clone)]
pub struct Controls {
    pub playing: bool,
    pub position: u32,
    pub buffered: Option<u32>,
    pub hover: Option<u32>,
    /// The pointer is over the card (the scrubber's handle shows).
    pub pointer: bool,
    pub ab: Option<(u32, u32)>,
    pub subtitles: bool,
    /// Which menu button is open (its glyph shows `accent`, its fill `accent_soft`).
    pub open: Option<Menu>,
    /// The media cannot play: play and the scrubber are off, duration unknown.
    pub broken: bool,
    /// Under 720 px: the end cluster folds into `⋯`.
    pub narrow: bool,
    pub title: (&'static str, &'static str),
    /// The window's width (the card's and the title's room).
    pub window_w: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Subtitles,
    Audio,
    Speed,
}

impl Default for Controls {
    fn default() -> Self {
        Controls {
            playing: true,
            position: V2.position,
            buffered: Some(V2.buffered),
            hover: None,
            pointer: true,
            ab: None,
            subtitles: true,
            open: None,
            broken: false,
            narrow: false,
            title: V2.title,
            window_w: crate::REVIEW.width,
        }
    }
}

/// The film frame (V1) on the black stage, letterboxed to the window.
pub fn film(window: Size) -> Element<'static, ()> {
    let (scene, seed) = V1;
    let h = (window.width / FILM).min(window.height);
    let frame = mock::photo(scene, seed, Size::new(h * FILM, h));
    media::stage(Stage::Video, media::contain(frame))
}

/// A generated photo `size` big with corners of `radius` cut out (transparent): the mock
/// frame of a rounded window. (The kit rounds the frame with `image::border_radius`, which the
/// headless renderer does not draw; the GPU one does.)
pub fn rounded(scene: Scene, seed: u64, size: Size, radius: f32) -> image::Handle {
    let (w, h) = ((size.width * 2.0) as u32, (size.height * 2.0) as u32);
    let mut px = lucidra_kit::testing::mock::rgba(scene, w, h, seed);
    let r = radius * 2.0;
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cx = fx.clamp(r, w as f32 - r);
            let cy = fy.clamp(r, h as f32 - r);
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let cover = (r - d + 0.5).clamp(0.0, 1.0);
            if cover < 1.0 {
                let i = ((y * w + x) * 4) as usize;
                px[i + 3] = (f32::from(px[i + 3]) * cover) as u8;
            }
        }
    }
    image::Handle::from_rgba(w, h, px)
}

/// A black stage (nothing decoded).
pub fn black() -> Element<'static, ()> {
    media::stage(Stage::Video, Space::new())
}

/// The media top bar of the Player: back at the start, the caption buttons at the end, on
/// `GLASS` (no text on the scrim).
pub fn top_bar() -> Element<'static, ()> {
    media::chrome_dark(|| {
        ft::top_bar(
            vec![ft::glass(Action::new(
                Icon::Back.directed(),
                t("Back", "رجوع"),
                "Esc",
                Some(()),
            ))],
            vec![ft::captions(
                [
                    t("Minimise", "تصغير"),
                    t("Maximise", "تكبير"),
                    t("Close", "إغلاق"),
                ],
                [Some(()), Some(()), Some(())],
            )],
        )
    })
}

fn act(icon: Icon, en: &'static str, ar: &'static str, keys: &'static str) -> Action<'static, ()> {
    Action::new(icon, t(en, ar), keys, Some(()))
}

/// The transport cluster: skip back, rewind, play / pause, fast forward, skip forward. Its
/// order and glyphs never mirror (spec §6.2): it is laid out left to right in both directions.
fn transport(c: &Controls) -> Element<'static, ()> {
    let _ltr = dir::scope(false);
    let live = (!c.broken).then_some(());
    let glyph = if c.playing { Icon::Pause } else { Icon::Play };
    let a = |icon, en, ar, keys| ft::action(Action::new(icon, t(en, ar), keys, live));
    dir::row(vec![
        a(Icon::SkipBack, "Previous", "السابق", "Shift+N"),
        a(Icon::Rewind, "Back 10 s", "رجوع 10 ث", "J"),
        container(media::primary_button(glyph, live))
            .padding([0.0, 4.0])
            .into(),
        a(Icon::FastForward, "Forward 10 s", "تقديم 10 ث", "L"),
        a(Icon::SkipForward, "Next", "التالي", "N"),
    ])
    .spacing(GAP)
    .align_y(Center)
    .into()
}

/// The end cluster: volume (+ its slider), subtitles, audio track, speed, picture in picture,
/// fullscreen; or, narrow, volume and `⋯`.
fn settings(c: &Controls) -> Element<'static, ()> {
    let open = |menu| c.open == Some(menu);
    let volume = dir::row(vec![
        ft::action(act(Icon::Volume2, "Mute", "كتم الصوت", "M")),
        container(slider::bare(0..=100, 72, VOLUME_W, false, |_| ()))
            .padding(dir::pad(Padding::ZERO.right(6.0)))
            .into(),
    ])
    .spacing(GAP)
    .align_y(Center)
    .into();
    if c.narrow {
        return dir::row(vec![
            volume,
            ft::action(act(Icon::More, "More", "المزيد", "")),
        ])
        .spacing(GAP)
        .align_y(Center)
        .into();
    }
    let cc = match c.subtitles {
        true => Icon::Captions,
        false => Icon::CaptionsOff,
    };
    dir::row(vec![
        volume,
        ft::action(
            act(cc, "Subtitles", "الترجمة", "C")
                .on(c.subtitles)
                .chosen(open(Menu::Subtitles)),
        ),
        ft::action(
            act(Icon::AudioLines, "Audio track", "مسار الصوت", "A").chosen(open(Menu::Audio)),
        ),
        ft::readout("1×".into(), t("Speed", "السرعة"), Some(())),
        ft::action(act(
            Icon::PictureInPicture,
            "Picture in picture",
            "صورة داخل صورة",
            "P",
        )),
        ft::action(act(Icon::Fullscreen, "Fullscreen", "ملء الشاشة", "F")),
    ])
    .spacing(GAP)
    .align_y(Center)
    .into()
}

/// The scrubber of `c`, V2's chapters and duration.
pub fn scrubber(c: &Controls) -> Scrubber<'static, ()> {
    let d = if c.broken { 0.0 } else { V2.duration as f32 };
    let mut s = Scrubber::new(d, c.position as f32)
        .chapters(V2.chapters.iter().map(|ch| ch.0 as f32))
        .handle(c.pointer)
        // the preview clears the card: the rail's distance to the card's top edge + the gap
        .lift(PAD[0] + 14.0 + lucidra_kit::tokens::player::PREVIEW_GAP)
        .on_seek(|_| ());
    if let Some(b) = c.buffered {
        s = s.buffered(b as f32);
    }
    if let Some((a, b)) = c.ab {
        s = s.ab(a as f32, b as f32);
    }
    if let Some(at) = c.hover {
        s = s.hover(hover(at));
    }
    s
}

/// The preview at `at`: V3's seek thumbnail and the chapter's title.
pub fn hover(at: u32) -> Hover {
    let chapter = V2.chapters.iter().rev().find(|ch| ch.0 <= at);
    let (scene, _) = V1;
    let thumb = rounded(
        scene,
        31 + u64::from(at % 7),
        Size::new(lucidra_kit::tokens::player::PREVIEW_W, 90.0),
        radius::CARD - lucidra_kit::tokens::player::PREVIEW_FRAME,
    );
    Hover {
        at: at as f32,
        chapter: chapter.map(|ch| t(ch.1, ch.2).to_string()),
        thumb: Some((thumb, FILM)),
    }
}

/// The controls card (a floating card over media, `card_edge`, radius 18).
pub fn card(c: &Controls) -> Element<'static, ()> {
    let c = c.clone();
    media::chrome_dark(move || {
        let role = Role::ROW_TITLE;
        let room = title_room(&c);
        let line = text::cut(
            t(c.title.0, c.title.1),
            text::size(role),
            text::font(role),
            room,
        );
        let title = text::text(role, line).color(lucidra_kit::themes::c().text);
        let mut middle: Vec<Element<'static, ()>> = vec![transport(&c)];
        if c.ab.is_some() {
            middle.push(ab_chip());
        }
        middle.push(
            container(title)
                .padding([0.0, 12.0])
                .width(Fill)
                .align_x(dir::start())
                .into(),
        );
        middle.push(settings(&c));
        let row = dir::row(middle)
            .spacing(4)
            .align_y(Center)
            .height(TRANSPORT_H)
            .width(Fill);
        let body = column![scrubber(&c).full(), row].width(Fill);
        media::card(body)
            .padding(Padding {
                top: PAD[0],
                right: PAD[1],
                bottom: PAD[2],
                left: PAD[1],
            })
            .width(Fill)
            .into()
    })
}

/// The `A–B` chip beside the transport while a loop is set (on: `accent`).
fn ab_chip() -> Element<'static, ()> {
    let figure = text::own(Role::CONTROL, "A–B").color(lucidra_kit::themes::c().accent);
    container(figure)
        .padding([4.0, 10.0])
        .style(|_| {
            container::Style::default()
                .background(lucidra_kit::themes::c().accent_soft)
                .border(iced::Border::default().rounded(radius::FULL))
        })
        .into()
}

/// The title's room in the transport row: the card's inside less both clusters (and the
/// `A–B` chip) and their gaps.
fn title_room(c: &Controls) -> f32 {
    let inner = card_w(c.window_w) - 2.0 * PAD[1];
    let transport = 4.0 * size::ICON_BUTTON + m::CONTROL_PRIMARY + 8.0 + 4.0 * GAP;
    let volume = size::ICON_BUTTON + GAP + VOLUME_W + 6.0;
    let end = match c.narrow {
        true => volume + GAP + size::ICON_BUTTON,
        false => volume + 4.0 * size::ICON_BUTTON + 44.0 + 5.0 * GAP,
    };
    let chip = if c.ab.is_some() { 56.0 } else { 0.0 };
    (inner - transport - end - chip - 3.0 * 4.0 - 24.0).max(40.0)
}

/// The card's width in a window `w` wide.
pub fn card_w(w: f32) -> f32 {
    (w - 2.0 * CARD_SIDE).min(CARD_MAX)
}

/// The controls card at the bottom centre of the window.
pub fn bottom(window: Size, card: Element<'static, ()>) -> Element<'static, ()> {
    container(container(card).width(card_w(window.width)))
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(Padding::ZERO.bottom(EDGE))
        .into()
}

/// Video, scrims, top bar and controls: the Player with its chrome shown, `extra` layers on top.
pub fn player(
    window: Size,
    stage: Element<'static, ()>,
    c: &Controls,
    extra: Vec<Element<'static, ()>>,
) -> Element<'static, ()> {
    let c = Controls {
        window_w: window.width,
        ..c.clone()
    };
    let mut layers = stack![
        media::scrims(stage, true, true),
        container(top_bar()).align_top(Fill),
        bottom(window, card(&c)),
    ]
    .width(Fill)
    .height(Fill);
    for e in extra {
        layers = layers.push(e);
    }
    layers.into()
}

/// A menu opened upward from the end cluster's button `from_end` buttons in from the card's
/// end (0 = the last button), its end edge on that button's end edge.
pub fn menu_above(
    window: Size,
    from_end: f32,
    rows: impl FnOnce() -> Vec<Element<'static, ()>>,
) -> Element<'static, ()> {
    let menu = media::chrome_dark(|| option_list::floating_menu(rows()));
    let side = (window.width - card_w(window.width)) / 2.0 + PAD[1] + from_end;
    let pad = dir::pad(Padding {
        right: side,
        bottom: EDGE + CARD_H + MENU_GAP,
        ..Padding::ZERO
    });
    container(menu)
        .width(Fill)
        .height(Fill)
        .align_x(dir::end())
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(pad)
        .into()
}

/// The room the end cluster's last `n` 34 px buttons (and `extra` px) take, with their gaps.
pub fn buttons_w(n: f32, extra: f32) -> f32 {
    n * size::ICON_BUTTON + n * GAP + extra
}

/// A menu's caption row (`SECTION`, in `text_sub`: spec §8.3).
pub fn menu_caption(en: &'static str, ar: &'static str) -> Element<'static, ()> {
    // (RTL: the container aligns the line; an aligned one-line RTL text is misplaced on stock
    // iced, PORTING.md)
    container(text::text(Role::SECTION, t(en, ar)).color(lucidra_kit::themes::c().text_sub))
        .padding([6.0, 10.0])
        .height(28)
        .width(Fill)
        .align_x(dir::start())
        .into()
}

/// One subtitle line, mpv's default look (`SUBTITLE`: white, a 2 px 85 % black outline, no
/// box), `lift` px above the window's bottom (raised over the controls card while it shows).
pub fn subtitle(window: Size, lift: f32) -> Element<'static, ()> {
    let (en, ar) = mock::SUBTITLE;
    let line = t(en, ar);
    let role = Role {
        size: (window.height / 800.0 * 26.0).round(),
        ..Role::CARD_HEADING
    };
    let line = |colour| {
        text::own(role, line)
            .color(colour)
            .wrapping(iced::widget::text::Wrapping::None)
    };
    // mpv's outline: the line drawn round itself, `SUBTITLE_OUTLINE_W` out, then on top
    let r = m::SUBTITLE_OUTLINE_W;
    let mut layers = stack![].width(Length::Shrink);
    for i in 0..16 {
        let a = i as f32 * std::f32::consts::TAU / 16.0;
        let (dx, dy) = (r * a.cos(), r * a.sin());
        layers = layers.push(container(line(m::SUBTITLE_OUTLINE)).padding(Padding {
            left: r + dx,
            right: r - dx,
            top: r + dy,
            bottom: r - dy,
        }));
    }
    layers = layers.push(container(line(m::SUBTITLE)).padding(r));
    container(layers)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(Padding::ZERO.bottom(lift))
        .into()
}

/// A floating card in the chrome (`media::card` look) centred in the window.
pub fn centred(content: Element<'static, ()>) -> Element<'static, ()> {
    container(content).center(Fill).into()
}
