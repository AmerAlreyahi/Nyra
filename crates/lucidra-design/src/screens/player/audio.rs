// SPDX-License-Identifier: GPL-3.0-or-later
//! Now playing (`now_playing.md`): the audio view with its queue (1280 × 800 and 1920 × 1080),
//! the narrow window with the queue folded into a toggle, and nothing playing.
use iced::widget::{Space, column, container, stack};
use iced::{Center, Color, Element, Fill, Size};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::floating_card;
use lucidra_kit::icon::Icon;
use lucidra_kit::icon_button::{self, State};
use lucidra_kit::now_playing::{self, Queue, Repeat, Row, Stage, Words};
use lucidra_kit::scrubber::Scrubber;
use lucidra_kit::tokens::{Role, player as p, settings};
use lucidra_kit::{dir, text};

use crate::mock::{A1, A2, Scene, t};

/// The window below which the queue folds into a toggle (`now_playing.md`).
pub const NARROW: Size = Size::new(1000.0, 700.0);
/// The playing track: A2's third.
const CURRENT: usize = 2;

fn words() -> Words {
    match dir::rtl() {
        false => Words::EN,
        true => Words {
            shuffle: "ترتيب عشوائي",
            previous: "السابق",
            play: "تشغيل",
            pause: "إيقاف مؤقت",
            next: "التالي",
            repeat: "تكرار",
            mute: "كتم الصوت",
            favourite: "المفضلة",
            up_next: "التالي في القائمة",
            more: "المزيد",
            queue: "قائمة التشغيل",
            clear: "مسح القائمة",
        },
    }
}

/// An album's cover: one generated square per album (A1 for Coastlines).
fn cover_seed(album: &str) -> u64 {
    match album {
        "Coastlines" => A1.1,
        "مدن" => 23,
        "Lanterns" => 24,
        "رسائل" => 25,
        "Small Hours" => 26,
        _ => 27,
    }
}

fn cover(album: &str, px: f32, corner: f32) -> iced::widget::image::Handle {
    super::chrome::rounded(
        Scene::Abstract,
        cover_seed(album),
        Size::new(px, px),
        corner,
    )
}

/// The art's mean colour (the stage card's tint).
fn mean(album: &str) -> Color {
    let px = lucidra_kit::testing::mock::rgba(Scene::Abstract, 32, 32, cover_seed(album));
    let n = (px.len() / 4) as f32;
    let sum = px.chunks(4).fold([0.0f32; 3], |a, p| {
        [
            a[0] + f32::from(p[0]),
            a[1] + f32::from(p[1]),
            a[2] + f32::from(p[2]),
        ]
    });
    Color::from_rgb(sum[0] / n / 255.0, sum[1] / n / 255.0, sum[2] / n / 255.0)
}

/// The window's title bar (48): back and the view's name at the start, the caption buttons at
/// the end.
fn title_bar() -> Element<'static, ()> {
    let quiet = |icon: Icon| icon_button::icon_button(icon.glyph(), State::default(), Some(()));
    dir::row(vec![
        quiet(Icon::Back.directed()),
        text::text(Role::CARD_HEADING, t("Now playing", "قيد التشغيل")).into(),
        Space::new().width(Fill).into(),
        quiet(Icon::Minimise),
        quiet(Icon::Maximise),
        quiet(Icon::Close),
    ])
    .spacing(8)
    .align_y(Center)
    .padding([0, 8])
    .height(settings::HEADER)
    .width(Fill)
    .into()
}

/// The pane with its title bar and `body` (the cards), 12 px gutters.
fn shell(body: Element<'static, ()>) -> Element<'static, ()> {
    let g = settings::GUTTER;
    floating_card::pane(
        column![
            title_bar(),
            container(body).padding(iced::Padding {
                top: 0.0,
                right: g,
                bottom: g,
                left: g,
            }),
        ]
        .width(Fill)
        .height(Fill),
        0.0,
    )
    .width(Fill)
    .height(Fill)
    .into()
}

fn stage(art_px: f32, toggle: bool) -> Element<'static, ()> {
    let track = A2[CURRENT];
    let progress = Scrubber::new(track.3 as f32, 72.0).on_seek(|_| ());
    let content = now_playing::stage(
        Stage {
            art: Some(cover(track.2, art_px, lucidra_kit::tokens::radius::CARD)),
            art_px,
            title: track.0,
            artist: track.1,
            album: track.2,
            year: None,
            progress: progress.full(),
            details: Vec::new(),
            playing: true,
            shuffle: false,
            repeat: Repeat::All,
            favourite: true,
            volume: 72,
            previous: true,
            words: words(),
        },
        |_| (),
    );
    let content: Element<'static, ()> = match toggle {
        false => content,
        true => stack![
            content,
            container(now_playing::queue_toggle(false, words(), |_| ()))
                .width(Fill)
                .align_x(dir::end())
                .padding(10),
        ]
        .into(),
    };
    now_playing::stage_card(content, Some(mean(track.2)))
}

fn queue() -> Element<'static, ()> {
    let rows = A2
        .iter()
        .map(|tr| Row {
            art: Some(cover(
                tr.2,
                p::QUEUE_ART,
                lucidra_kit::tokens::radius::MENU_ITEM,
            )),
            title: tr.0,
            artist: tr.1,
            seconds: tr.3,
            failed: false,
        })
        .collect();
    let total: u32 = A2.iter().map(|tr| tr.3).sum();
    let summary = match dir::rtl() {
        false => format!("{} songs · {} min", A2.len(), total / 60),
        true => format!("{} أغنية · {} دقيقة", A2.len(), total / 60),
    };
    now_playing::queue(
        Queue {
            rows,
            start: 0,
            total: 0,
            current: CURRENT,
            focused: None,
            summary,
            words: words(),
        },
        |_| (),
    )
}

pub fn now_playing() -> Element<'static, ()> {
    shell(now_playing::cards(stage(p::ART, false), Some(queue())))
}

pub fn now_playing_wide() -> Element<'static, ()> {
    shell(now_playing::cards(stage(p::ART_WIDE, false), Some(queue())))
}

pub fn now_playing_narrow() -> Element<'static, ()> {
    shell(now_playing::cards(stage(p::ART - 40.0, true), None))
}

/// Nothing playing: the empty state in the stage card, no queue.
pub fn now_playing_empty() -> Element<'static, ()> {
    let block = empty_state::empty_state(EmptyState {
        glyph: Icon::Music,
        headline: t("Nothing playing", "لا شيء قيد التشغيل"),
        body: t(
            "Open a song or an album, or pick something from your music.",
            "افتح أغنية أو ألبومًا، أو اختر شيئًا من موسيقاك.",
        ),
        primary: Some((t("Open music", "فتح موسيقى"), ())),
        secondary: Some((t("Go to Music", "الانتقال إلى الموسيقى"), ())),
        keys: &["Ctrl", "O"],
    });
    let card = floating_card::floating_card(empty_state::placed(block))
        .width(Fill)
        .height(Fill);
    shell(card.into())
}
