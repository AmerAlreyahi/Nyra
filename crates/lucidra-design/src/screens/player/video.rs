// SPDX-License-Identifier: GPL-3.0-or-later
//! The video Player's states (`screens.md` Review PR 1, `flows/02-play-video-pip-back.md`).
use iced::widget::{Space, column, container, image, stack};
use iced::{Center, Element, Fill, Length, Padding, Size};
use lucidra_kit::button::{self, Kind};
use lucidra_kit::error_card::{ErrorCard, Words, error_card};
use lucidra_kit::scrubber::timecode;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{dir, keycap, media, modal, option_list, text};

use super::chrome::{self, Controls, Menu};
use crate::mock::{self, V2, V2_AB, V2_RESUME, V3_HOVER, t};
use crate::{MIN, REVIEW, WIDE};

/// The subtitle's lift over the controls card while it shows (§9.1: card + 16).
fn lifted() -> f32 {
    chrome::EDGE + chrome::CARD_H + 16.0
}

/// Controls shown, playing, CC on: the subtitle lifted clear of the card.
fn shown(window: Size) -> Element<'static, ()> {
    chrome::player(
        window,
        chrome::film(window),
        &Controls {
            pointer: false,
            ..Controls::default()
        },
        vec![chrome::subtitle(window, lifted())],
    )
}

pub fn controls() -> Element<'static, ()> {
    shown(REVIEW)
}

pub fn controls_wide() -> Element<'static, ()> {
    shown(WIDE)
}

/// Fullscreen, chrome hidden: the film and the subtitle at its low position, nothing else.
pub fn hidden() -> Element<'static, ()> {
    let w = REVIEW;
    stack![
        chrome::film(w),
        chrome::subtitle(w, (w.height * 0.06).round())
    ]
    .into()
}

/// The pointer over the scrubber at 0:41:07: preview, chapter, hover line, handle.
pub fn scrub_hover() -> Element<'static, ()> {
    let w = REVIEW;
    chrome::player(
        w,
        chrome::film(w),
        &Controls {
            hover: Some(V3_HOVER),
            ..Controls::default()
        },
        vec![],
    )
}

/// The subtitle menu, opened upward from CC.
pub fn subtitles_menu() -> Element<'static, ()> {
    let w = REVIEW;
    let tracks = mock::V4_SUBTITLES;
    let menu = chrome::menu_above(w, chrome::buttons_w(3.0, 44.0 + 2.0), move || {
        vec![
            chrome::menu_caption("Subtitles", "الترجمة"),
            option_list::floating_item(t("Off", "إيقاف"), false, None, false, false, ()),
            option_list::floating_item(t(tracks[0].0, tracks[0].1), false, None, false, true, ()),
            option_list::floating_item(tracks[1].0, false, None, false, false, ()),
            option_list::floating_item(tracks[2].0, false, None, false, false, ()),
            option_list::floating_item(
                t("Load file…", "تحميل ملف…"),
                false,
                None,
                false,
                false,
                (),
            ),
            option_list::floating_separator(),
            option_list::floating_item(
                t("Delay", "التأخير"),
                false,
                Some("0.0 s".into()),
                false,
                false,
                (),
            ),
            option_list::floating_item(
                t("Size", "الحجم"),
                false,
                Some("100%".into()),
                false,
                false,
                (),
            ),
        ]
    });
    chrome::player(
        w,
        chrome::film(w),
        &Controls {
            open: Some(Menu::Subtitles),
            ..Controls::default()
        },
        vec![menu],
    )
}

/// The audio track menu, opened upward from its button.
pub fn audio_menu() -> Element<'static, ()> {
    let w = REVIEW;
    let tracks = mock::V4_AUDIO;
    let menu = chrome::menu_above(w, chrome::buttons_w(2.0, 44.0 + 2.0), move || {
        vec![
            chrome::menu_caption("Audio track", "مسار الصوت"),
            option_list::floating_item(t(tracks[0].0, tracks[0].1), false, None, false, true, ()),
            option_list::floating_item(t(tracks[1].0, tracks[1].1), false, None, false, false, ()),
        ]
    });
    chrome::player(
        w,
        chrome::film(w),
        &Controls {
            open: Some(Menu::Audio),
            ..Controls::default()
        },
        vec![menu],
    )
}

/// The speed menu, opened upward from the `1×` readout.
pub fn speed_menu() -> Element<'static, ()> {
    let w = REVIEW;
    let menu = chrome::menu_above(w, chrome::buttons_w(2.0, 0.0), || {
        let mut rows = vec![chrome::menu_caption("Speed", "السرعة")];
        for (label, current) in [
            ("0.5×", false),
            ("0.75×", false),
            ("1×", true),
            ("1.25×", false),
            ("1.5×", false),
            ("2×", false),
        ] {
            rows.push(option_list::floating_item(
                label,
                false,
                (label == "1×").then(|| "\\".to_string()),
                false,
                current,
                (),
            ));
        }
        rows
    });
    chrome::player(
        w,
        chrome::film(w),
        &Controls {
            open: Some(Menu::Speed),
            ..Controls::default()
        },
        vec![menu],
    )
}

/// The resume card over the first frame: Resume (Enter) / Start over, its countdown line.
pub fn resume() -> Element<'static, ()> {
    let w = REVIEW;
    let at = timecode(V2_RESUME as f32, V2.duration as f32);
    let card = media::chrome_dark(move || {
        let chapter = V2
            .chapters
            .iter()
            .rev()
            .find(|ch| ch.0 <= V2_RESUME)
            .unwrap();
        let thumb = chrome::hover(V2_RESUME).thumb.unwrap().0;
        let thumb = image(thumb)
            .width(128)
            .height(72)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(radius::CONTROL);
        let words = column![
            text::text(
                Role::CARD_HEADING,
                match dir::rtl() {
                    true => format!("المتابعة من {at}؟"),
                    false => format!("Resume from {at}?"),
                }
            ),
            text::sub(
                Role::ROW_DESC,
                match dir::rtl() {
                    true => format!("الفصل 4 · {}", chapter.2),
                    false => format!("Chapter 4 · {}", chapter.1),
                }
            ),
        ]
        .spacing(4)
        .width(Fill)
        .align_x(dir::start());
        let top = dir::row(vec![thumb.into(), words.into()])
            .spacing(14)
            .align_y(Center);
        let buttons = dir::row(vec![
            Space::new().width(Fill).into(),
            button::button(
                button::label(t("Start over", "البدء من جديد")),
                Kind::Quiet,
                Some(()),
            ),
            button::regular(t("Resume", "متابعة"), true, Some(())),
        ])
        .spacing(8)
        .align_y(Center);
        // the 8 s countdown: 3 s gone
        let countdown = dir::row(vec![
            container(Space::new().width(Fill).height(2))
                .width(Length::FillPortion(5))
                .style(|_| {
                    container::Style::default()
                        .background(c().accent)
                        .border(iced::Border::default().rounded(1))
                })
                .into(),
            Space::new().width(Length::FillPortion(3)).into(),
        ])
        .width(Fill);
        media::card(
            column![
                container(column![top, buttons].spacing(14)).padding([16, 16]),
                container(countdown).padding(Padding {
                    left: 18.0,
                    right: 18.0,
                    bottom: 1.0,
                    top: 0.0
                }),
            ]
            .width(400),
        )
        .into()
    });
    chrome::player(
        w,
        chrome::film(w),
        &Controls {
            playing: false,
            position: 0,
            buffered: Some(30),
            pointer: false,
            ..Controls::default()
        },
        vec![chrome::centred(card)],
    )
}

/// An A-B loop set (0:10:00 → 0:11:30): the band on the rail and the `A–B` chip on.
pub fn ab_loop() -> Element<'static, ()> {
    let w = REVIEW;
    chrome::player(
        w,
        chrome::film(w),
        &Controls {
            ab: Some(V2_AB),
            position: 642,
            // pointer away: the A and B marks and the band read without the handle over them
            pointer: false,
            ..Controls::default()
        },
        vec![],
    )
}

/// The file cannot play: the error card in the stage, play and seeking off, controls stay.
pub fn error() -> Element<'static, ()> {
    let w = REVIEW;
    let card = media::chrome_dark(|| {
        media::card(error_card(ErrorCard {
            headline: t("Can't play this video", "تعذّر تشغيل هذا الفيديو").into(),
            hint: t(
                "There's no decoder for this format (ProRes 4444 XQ). Your system player may be able to open it.",
                "لا يوجد مفكّك ترميز لهذه الصيغة (ProRes 4444 XQ). قد يتمكّن مشغّل النظام من فتحه.",
            )
            .into(),
            detail: format!("{} · codec prores_ks (apcn) unsupported", mock::V5_FILE),
            width: 420.0,
            open: false,
            on_details: (),
            fix: Some((t("Open with system player", "فتح بمشغّل النظام"), ())),
            retry: Some(()),
            words: Words {
                show: t("Show details", "إظهار التفاصيل"),
                hide: t("Hide details", "إخفاء التفاصيل"),
                retry: t("Retry", "إعادة المحاولة"),
            },
        }))
        .padding(6)
        .width(432)
        .into()
    });
    chrome::player(
        w,
        chrome::black(),
        &Controls {
            playing: false,
            position: 0,
            buffered: None,
            pointer: false,
            broken: true,
            subtitles: false,
            title: (mock::V5_FILE, mock::V5_FILE),
            ..Controls::default()
        },
        vec![chrome::centred(card)],
    )
}

/// The smallest window (720 × 480): the end cluster folded into `⋯`.
pub fn narrow() -> Element<'static, ()> {
    let w = MIN;
    chrome::player(
        w,
        chrome::film(w),
        &Controls {
            narrow: true,
            ..Controls::default()
        },
        vec![],
    )
}

/// One shortcut row: what it does, then its keys as keycaps (never mirrored, never translated).
fn shortcut(
    en: &'static str,
    ar: &'static str,
    keys: &'static [&'static str],
) -> Element<'static, ()> {
    let caps = keys.iter().map(|k| {
        let w = (text::width(k, text::size(Role::KEYCAP), text::font(Role::KEYCAP)) + 14.0)
            .max(24.0)
            .ceil();
        container(keycap::keycap::<()>(*k)).width(w).into()
    });
    let caps = {
        let _ltr = dir::scope(false);
        dir::row(caps.collect::<Vec<_>>()).spacing(4)
    };
    dir::row(vec![
        container(text::text(Role::MENU, t(en, ar)))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        caps.into(),
    ])
    .align_y(Center)
    .height(32)
    .width(Fill)
    .into()
}

fn section(
    en: &'static str,
    ar: &'static str,
    rows: Vec<Element<'static, ()>>,
) -> Element<'static, ()> {
    let head = container(text::text(Role::SECTION, t(en, ar)).color(c().text_sub))
        .width(Fill)
        .align_x(dir::start())
        .padding(Padding::ZERO.bottom(6.0));
    let mut col = column![head].width(Fill);
    for r in rows {
        col = col.push(r);
    }
    col.into()
}

/// The `?` sheet over the Player: every Player key (spec §10.3) with its keycaps.
pub fn shortcuts() -> Element<'static, ()> {
    let w = REVIEW;
    let base = chrome::player(
        w,
        chrome::film(w),
        &Controls {
            pointer: false,
            ..Controls::default()
        },
        vec![],
    );
    media::chrome_dark(move || {
        let playback = section(
            "Playback",
            "التشغيل",
            vec![
                shortcut("Play / pause", "تشغيل / إيقاف مؤقت", &["Space"]),
                shortcut("Seek 5 s", "تنقّل 5 ث", &["←", "→"]),
                shortcut("Seek 1 s", "تنقّل 1 ث", &["Shift", "←", "→"]),
                shortcut("Back / forward 10 s", "رجوع / تقديم 10 ث", &["J", "L"]),
                shortcut("Frame back / forward", "إطار للخلف / للأمام", &[",", "."]),
                shortcut("Slower / faster", "أبطأ / أسرع", &["[", "]"]),
                shortcut("Normal speed", "السرعة العادية", &["\\"]),
                shortcut(
                    "Previous / next chapter",
                    "الفصل السابق / التالي",
                    &["PgUp", "PgDn"],
                ),
                shortcut("Start / end", "البداية / النهاية", &["Home", "End"]),
                shortcut("A-B loop", "تكرار A-B", &["B"]),
            ],
        );
        let view = section(
            "Sound and view",
            "الصوت والعرض",
            vec![
                shortcut("Volume", "مستوى الصوت", &["↑", "↓"]),
                shortcut("Mute", "كتم الصوت", &["M"]),
                shortcut("Subtitles menu", "قائمة الترجمة", &["C"]),
                shortcut("Next subtitle track", "مسار الترجمة التالي", &["V"]),
                shortcut("Audio track", "مسار الصوت", &["A"]),
                shortcut("Picture in picture", "صورة داخل صورة", &["P"]),
                shortcut("Fullscreen", "ملء الشاشة", &["F"]),
                shortcut("Screenshot", "لقطة شاشة", &["S"]),
                shortcut(
                    "Previous / next in playlist",
                    "السابق / التالي في القائمة",
                    &["Shift+N", "N"],
                ),
                shortcut("Shortcuts", "الاختصارات", &["?"]),
            ],
        );
        let body = column![
            modal::header(
                t("Keyboard shortcuts", "اختصارات لوحة المفاتيح"),
                Some(t("Player", "المشغّل")),
                ()
            ),
            Space::new().height(14),
            dir::row(vec![playback, view]).spacing(32).width(Fill),
        ]
        .width(Fill);
        modal::over(base, container(body).padding([18, 22]), 760.0, ())
    })
}
