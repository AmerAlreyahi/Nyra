// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/testing/gallery.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The kit's gallery: one sheet per component (`tests/fixtures/kit/<component>-
//! <theme>@<scale>x.png`), its states and variants as rows, Latin (left to right)
//! and Arabic (built right to left, `dir::scope`) as columns, in Sapphire and
//! Daylight, at 1x and 2x. Each cell is drawn on its own (one
//! cursor per cell: hover, press, a click that focuses), then laid into the
//! sheet. `LUCIDRA_UPDATE_GOLDEN=1` writes the sheets anew.
use iced::widget::{container, text};
use iced::{Element, Event, Fill, Point, Size, mouse};

use super::super::themes::{self, c};
use super::super::tokens::{Role, radius};
use super::super::{
    button, card, chip, choice_card, divider, error_card, field, floating_card, header, height_of,
    nav_card, page_head, panel_frame, progress, scroll, search_card, section, segmented,
    setting_row, surface, theme_preview, toast,
};
use super::{golden, shot};

/// The state names' column.
const LABEL: f32 = 112.0;

#[derive(Clone, Copy)]
enum Act {
    Rest,
    Hover,
    Press,
    /// Press and release: focuses a field.
    Click,
    /// Tab in a `focus::scope`: the first stop focused, its soft background shown.
    Tab,
}

struct Row {
    state: &'static str,
    act: Act,
    /// Where the cursor is across the cell (else its middle).
    x: Option<f32>,
    view: Box<dyn Fn(bool) -> Element<'static, ()>>,
}

fn row(
    state: &'static str,
    act: Act,
    view: impl Fn(bool) -> Element<'static, ()> + 'static,
) -> Row {
    Row {
        state,
        act,
        x: None,
        view: Box::new(view),
    }
}

/// Latin or Arabic.
fn s(arabic: bool, latin: &'static str, ar: &'static str) -> &'static str {
    if arabic { ar } else { latin }
}

fn on_bg(content: impl Into<Element<'static, ()>>) -> Element<'static, ()> {
    container(content)
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style::default().background(c().bg))
        .into()
}

/// The scales every sheet is drawn at.
const SCALES: [f32; 2] = [1.0, 2.0];

fn cell(r: &Row, arabic: bool, size: Size, scale: f32) -> Vec<u8> {
    // Lucidra: the Arabic column is built right to left as a whole.
    let _dir = super::super::dir::scope(arabic);
    let at = Point::new(r.x.unwrap_or(size.width / 2.0), size.height / 2.0);
    let moved = Event::Mouse(mouse::Event::CursorMoved { position: at });
    let down = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let up = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let (cursor, events) = match r.act {
        Act::Rest => (None, vec![]),
        Act::Hover => (Some(at), vec![moved]),
        Act::Press => (Some(at), vec![moved, down]),
        Act::Click => (Some(at), vec![moved, down, up]),
        Act::Tab => (
            None,
            vec![shot::named(iced::keyboard::key::Named::Tab, false)[1].clone()],
        ),
    };
    let view = match r.act {
        Act::Tab => super::super::focus::scope((r.view)(arabic)),
        _ => (r.view)(arabic),
    };
    let view = on_bg(container(view).center(Fill).padding([0, 16]));
    shot::render_with_at(view, size, scale, cursor, &events)
}

fn label(state: &'static str, height: f32, scale: f32) -> Vec<u8> {
    let view = on_bg(
        container(super::super::text::text(Role::ROW_DESC, state))
            .center_y(Fill)
            .padding([0, 12]),
    );
    shot::render_with_at(view, Size::new(LABEL, height), scale, None, &[])
}

/// The sheet of `component` (cells of `size`) in Sapphire and Daylight, at
/// each of `SCALES`, against its golden images.
fn sheet(component: &str, size: Size, rows: &[Row]) {
    if !golden::enabled() {
        return;
    }
    golden::each_theme(|theme, failed| {
        for scale in SCALES {
            let px = |v: f32| (v * scale).round() as usize;
            let (cw, ch, lw) = (px(size.width), px(size.height), px(LABEL));
            let w = lw + 2 * cw;
            let mut pixels = vec![0; w * ch * rows.len() * 4];
            for (i, r) in rows.iter().enumerate() {
                let parts = [
                    (0, lw, label(r.state, size.height, scale)),
                    (lw, cw, cell(r, false, size, scale)),
                    (lw + cw, cw, cell(r, true, size, scale)),
                ];
                for (x, pw, part) in parts {
                    for y in 0..ch {
                        let to = ((i * ch + y) * w + x) * 4;
                        pixels[to..to + pw * 4]
                            .copy_from_slice(&part[y * pw * 4..(y + 1) * pw * 4]);
                    }
                }
            }
            let name = format!("{component}-{}@{scale}x", theme.id);
            let (w, h) = (w as u32, (ch * rows.len()) as u32);
            if let Err(e) = golden::compare("kit", &name, w, h, &pixels) {
                failed.push(e);
            }
        }
    });
}

#[test]
fn text_sheet() {
    use super::super::text::text;
    let roles = [
        ("page title", Role::PAGE_TITLE),
        ("row title", Role::ROW_TITLE),
        ("row desc", Role::ROW_DESC),
        ("nav", Role::NAV),
        ("control", Role::CONTROL),
        ("bar pill", Role::BAR_PILL),
        ("chat", Role::CHAT),
        ("card title", Role::CARD_TITLE),
        ("card desc", Role::CARD_DESC),
        ("badge", Role::BADGE),
        ("keycap", Role::KEYCAP),
        ("section", Role::SECTION),
        ("app name", Role::APP_NAME),
    ];
    let rows: Vec<_> = (roles.into_iter())
        .map(|(state, role)| {
            row(state, Act::Rest, move |ar| {
                text(role, s(ar, "Search in browser", "بحث في المتصفح")).into()
            })
        })
        .collect();
    sheet("text", Size::new(260.0, 36.0), &rows);
}

#[test]
fn icon_sheet() {
    use super::super::icon::{Icon, icon};
    // Lucidra: a row holds `PER_ROW` icons in `Icon::ALL` order (the sheet grew past 150).
    const PER_ROW: usize = 12;
    const STATES: [&str; 14] = [
        "1-12", "13-24", "25-36", "37-48", "49-60", "61-72", "73-84", "85-96", "97-108", "109-120",
        "121-132", "133-144", "145-156", "157-168",
    ];
    assert!(
        Icon::ALL.len() <= PER_ROW * STATES.len(),
        "add a state name"
    );
    let mut rows = Vec::new();
    for (n, chunk) in Icon::ALL.chunks(PER_ROW).enumerate() {
        for px in [14.0, 16.0] {
            let chunk = chunk.to_vec();
            rows.push(row(STATES[n], Act::Rest, move |_| {
                let glyphs = chunk
                    .iter()
                    .map(|&i| container(icon(i, px).color(c().text)).center_x(24).into());
                iced::widget::Row::with_children(glyphs).into()
            }));
        }
    }
    sheet("icon", Size::new(320.0, 36.0), &rows);
}

#[test]
fn surface_sheet() {
    use surface::{Material, surface};
    let rows: Vec<_> = [
        ("window", Material::Window),
        ("recessed", Material::Recessed),
        ("widget", Material::Widget),
        ("tile", Material::Tile),
        ("tray", Material::Tray),
    ]
    .into_iter()
    .map(|(state, m)| {
        row(state, Act::Rest, move |ar| {
            let line =
                super::super::text::text(Role::ROW_DESC, s(ar, "Copying files", "جارٍ نسخ الملفات"));
            surface(m, radius::CARD, line)
                .padding(12)
                .width(Fill)
                .into()
        })
    })
    .collect();
    sheet("surface", Size::new(240.0, 72.0), &rows);
}

#[test]
fn button_sheet() {
    use button::{Kind, button, cta_label, label};
    fn content(kind: Kind, ar: bool) -> Element<'static, ()> {
        match kind {
            Kind::Accent => cta_label(s(ar, "Install", "تثبيت"), Some(" · 19 MB".into())),
            Kind::Success => cta_label(s(ar, "Launch", "تشغيل"), None),
            Kind::Danger => cta_label(s(ar, "Uninstall", "إزالة التثبيت"), None),
            Kind::Elevated => label(s(ar, "Browse…", "استعراض…")).into(),
            Kind::Quiet => text(s(ar, "Customize install ▾", "تخصيص التثبيت"))
                .size(11.5)
                .into(),
            Kind::Remove => label(s(ar, "Clear all", "مسح الكل")).into(),
        }
    }
    let mut rows = Vec::new();
    for kind in Kind::ALL {
        let name = match kind {
            Kind::Elevated => ["elevated", "  hover", "  pressed", "  disabled"],
            Kind::Accent => ["accent", "  hover", "  pressed", "  disabled"],
            Kind::Success => ["success", "  hover", "  pressed", "  disabled"],
            Kind::Danger => ["danger", "  hover", "  pressed", "  disabled"],
            Kind::Quiet => ["quiet", "  hover", "  pressed", "  disabled"],
            Kind::Remove => ["remove", "  hover", "  pressed", "  disabled"],
        };
        for (state, act, enabled) in [
            (name[0], Act::Rest, true),
            (name[1], Act::Hover, true),
            (name[2], Act::Press, true),
            (name[3], Act::Rest, false),
        ] {
            rows.push(row(state, act, move |ar| {
                button(content(kind, ar), kind, enabled.then_some(()))
            }));
        }
    }
    for (state, act, accent, enabled) in [
        ("regular", Act::Rest, false, true),
        ("  hover", Act::Hover, false, true),
        ("  disabled", Act::Rest, false, false),
        ("regular accent", Act::Rest, true, true),
        ("  hover", Act::Hover, true, true),
        ("  disabled", Act::Rest, true, false),
    ] {
        rows.push(row(state, act, move |ar| {
            button::regular(s(ar, "Download", "تنزيل"), accent, enabled.then_some(()))
        }));
    }
    for (state, act, on) in [
        ("switch on", Act::Rest, true),
        ("  hover", Act::Hover, true),
        ("switch off", Act::Rest, false),
    ] {
        rows.push(row(state, act, move |ar| {
            button::switch(s(ar, "Include screen", "تضمين الشاشة"), on, ())
        }));
    }
    sheet("button", Size::new(260.0, 60.0), &rows);
}

#[test]
fn segmented_sheet() {
    use segmented::segmented;
    let three = |ar| {
        let options = [
            (0, s(ar, "System", "النظام")),
            (1, s(ar, "Light", "فاتح")),
            (2, s(ar, "Dark", "داكن")),
        ];
        segmented(&options, 0, 0, 1.0, |_| ())
    };
    let rows = vec![
        row("3, hover", Act::Hover, three),
        row("3, pressed", Act::Press, three),
    ];
    sheet("segmented", Size::new(320.0, 48.0), &rows);
}

#[test]
fn field_sheet() {
    use field::field;
    let value = |ar| {
        s(
            ar,
            r"C:\Program Files\OpenCircle\",
            r"C:\المستخدمون\OpenCircle\",
        )
    };
    let rows = vec![
        row("rest", Act::Rest, move |ar| {
            field(value(ar), Some(|_| ()), ())
        }),
        row("hover", Act::Hover, move |ar| {
            field(value(ar), Some(|_| ()), ())
        }),
        row("focused", Act::Click, move |ar| {
            field(value(ar), Some(|_| ()), ())
        }),
        row("read-only", Act::Rest, move |ar| {
            field(value(ar), None::<fn(String)>, ())
        }),
    ];
    sheet("field", Size::new(260.0, 44.0), &rows);
}

#[test]
fn chip_sheet() {
    use chip::Tone;
    let status =
        |tone| move |ar| chip::status(s(ar, "Auto-save active", "الحفظ التلقائي يعمل"), tone);
    let rows = vec![
        row("accent", Act::Rest, |ar| {
            chip::chip(s(ar, "v0.2.0", "الإصدار 0.2.0").to_string())
        }),
        row("tag", Act::Rest, |ar| {
            chip::tag(s(ar, "Experimental", "تجريبي"))
        }),
        row("badge", Act::Rest, |ar| chip::badge(s(ar, "Exp", "تجريبي"))),
        row("pill", Act::Rest, |ar| {
            chip::pill(s(ar, "Pure Rust · iced", "رست خالص"), false, None)
        }),
        row("pill, mono 155", Act::Rest, |ar| {
            chip::pill(s(ar, "Apache-2.0", "أباتشي 2.0"), true, Some(155.0))
        }),
        row("status ok", Act::Rest, status(Tone::Ok)),
        row("status busy", Act::Rest, status(Tone::Busy)),
        row("status error", Act::Rest, status(Tone::Error)),
        row("dot", Act::Rest, |_| {
            chip::dot(super::super::tokens::fixed::SUCCESS)
        }),
        row("done", Act::Rest, |_| chip::done()),
        row("emblem", Act::Rest, |_| {
            chip::emblem(super::super::icon::Icon::Translate)
        }),
        row("attached", Act::Rest, |ar| {
            let label = s(ar, "Screen selection", "تحديد الشاشة");
            chip::attached("UI", label, "420×260 px".into())
        }),
    ];
    sheet("chip", Size::new(200.0, 48.0), &rows);
}

#[test]
fn card_sheet() {
    let rows = vec![row("info", Act::Rest, |ar| {
        card::card(super::super::text::text(
            Role::ROW_TITLE,
            s(ar, "Made by others", "صنعه آخرون"),
        ))
    })];
    let theme = |selected| {
        move |_| {
            card::theme_card(
                &super::super::themes::EMERALD,
                ("Emerald", "Deep forest jade"),
                selected,
                (),
            )
        }
    };
    let look = |selected, on: Option<()>| {
        move |ar| {
            let l = &super::super::looks::SPECTRUM;
            let name = s(ar, l.name, "طيف");
            super::super::theme_preview::look_mini_card(&l.glow, name, selected, on)
        }
    };
    let chat = |starred, selected| {
        move |ar| {
            let title = s(
                ar,
                "Translate Japanese RPG dialogue in-place",
                "ترجمة حوار لعبة يابانية في مكانه",
            );
            card::chat(card::Chat {
                title,
                when: s(ar, "18m ago", "قبل 18 دقيقة").into(),
                crop: Some("680×190 px".into()),
                starred,
                selected,
                width: 228.0,
                open: (),
                star: (),
                delete: (),
                delete_label: s(ar, "Del", "حذف"),
            })
        }
    };
    let rows = rows
        .into_iter()
        .chain([
            row("theme", Act::Rest, theme(false)),
            row("theme hover", Act::Hover, theme(false)),
            row("theme selected", Act::Rest, theme(true)),
            row("look", Act::Rest, look(false, Some(()))),
            row("look hover", Act::Hover, look(false, Some(()))),
            row("look selected", Act::Rest, look(true, Some(()))),
            row("look not offered", Act::Rest, look(false, None)),
            row("chat", Act::Rest, chat(false, false)),
            row("chat hover", Act::Hover, chat(false, false)),
            row("chat starred", Act::Rest, chat(true, false)),
            row("chat selected", Act::Rest, chat(true, true)),
        ])
        .collect::<Vec<_>>();
    sheet("card", Size::new(260.0, 84.0), &rows);
}

/// `error_card`: a short cause with Retry, a long one clamped to two lines
/// (fix + Retry), and opened.
#[test]
fn error_card_sheet() {
    use error_card::{ErrorCard, error_card};
    const LONG: &str = "HTTP 404: This model models/old-model is no longer available. Please \
                        update your code to use a newer model for the latest features.";
    const LONG_AR: &str = "HTTP 404: هذا النموذج لم يعد متاحًا. يرجى تحديث التطبيق لاستخدام \
                           نموذج أحدث للحصول على أحدث الميزات والتحسينات المتاحة الآن.";
    let view = |long: bool, open: bool| {
        move |ar| {
            let (headline, detail) = match long {
                true => (
                    s(ar, "This model isn't available", "هذا النموذج غير متاح"),
                    s(ar, LONG, LONG_AR),
                ),
                false => (
                    s(ar, "Gemini is busy right now", "Gemini مشغول الآن"),
                    "HTTP 503",
                ),
            };
            let fix = match long {
                true => (s(ar, "Choose another model", "اختر نموذجًا آخر"), ()),
                false => ("Retry", ()),
            };
            error_card(ErrorCard {
                headline: headline.into(),
                hint: String::new(),
                detail: detail.into(),
                width: 388.0,
                open,
                on_details: (),
                fix: Some(fix),
                retry: long.then_some(()),
                words: crate::error_card::Words {
                    show: s(ar, "Show details", "إظهار التفاصيل"),
                    hide: s(ar, "Hide details", "إخفاء التفاصيل"),
                    retry: s(ar, "Retry", "إعادة المحاولة"),
                },
            })
        }
    };
    let rows = vec![
        row("short", Act::Rest, view(false, false)),
        row("clamped", Act::Rest, view(true, false)),
        row("open", Act::Rest, view(true, true)),
    ];
    sheet("error_card", Size::new(420.0, 170.0), &rows);
}

#[test]
fn scroll_sheet() {
    let lines = |ar| {
        let line = move |_| super::super::text::text(Role::ROW_DESC, s(ar, "A line", "سطر"));
        scroll::scroll(iced::widget::column((0..8).map(|i| line(i).into())))
            .height(Fill)
            .into()
    };
    let rows = vec![row("overflowing", Act::Rest, lines)];
    sheet("scroll", Size::new(160.0, 72.0), &rows);
}

#[test]
fn setting_row_sheet() {
    use segmented::boolean;
    let off_on = |ar| [s(ar, "Off", "إيقاف"), s(ar, "On", "تشغيل")];
    let rows = vec![row("row", Act::Rest, move |ar| {
        setting_row::row(
            setting_row::title(s(ar, "Start with Windows", "التشغيل مع ويندوز")),
            s(ar, "Waits in the tray", "ينتظر في شريط المهام"),
            boolean(
                s(ar, "Start with Windows", "التشغيل مع ويندوز"),
                off_on(ar),
                true,
                |_| (),
            ),
        )
    })];
    sheet("setting_row", Size::new(560.0, 120.0), &rows);
}

#[test]
fn divider_sheet() {
    let rows = vec![row("rest", Act::Rest, |_| divider::divider())];
    sheet("divider", Size::new(160.0, 24.0), &rows);
}

#[test]
fn progress_sheet() {
    let rows: Vec<_> = [("0 %", 0.0), ("46 %", 0.46), ("100 %", 1.0)]
        .into_iter()
        .map(|(state, share)| row(state, Act::Rest, move |_| progress::bar(share)))
        .collect();
    sheet("progress", Size::new(240.0, 36.0), &rows);
}

/// Lucidra's window buttons (ADR 0009): rounded, Close red under the cursor; mirrored in RTL
/// (the right one is Minimise there).
#[test]
fn window_buttons_sheet() {
    const SIZE: Size = Size::new(140.0, 44.0);
    let names = |ar| header::WindowButtonNames {
        minimise: s(ar, "Minimise", "تصغير"),
        maximise: s(ar, "Maximise", "تكبير"),
        restore: s(ar, "Restore", "استعادة"),
        close: s(ar, "Close", "إغلاق"),
    };
    let buttons = move |maximised, hot| {
        move |ar| {
            on_bg(container(header::window_buttons(maximised, hot, names(ar), |_| ())).center(Fill))
        }
    };
    let rows = vec![
        row("rest", Act::Rest, buttons(false, false)),
        Row {
            x: Some(70.0),
            ..row("middle hover", Act::Hover, buttons(false, false))
        },
        Row {
            x: Some(112.0),
            ..row("right hover", Act::Hover, buttons(false, false))
        },
        row("snap hot", Act::Rest, buttons(false, true)),
        row("maximised", Act::Rest, buttons(true, false)),
    ];
    sheet("window-buttons", SIZE, &rows);
}

#[test]
fn header_sheet() {
    const SIZE: Size = Size::new(360.0, 52.0);
    let title = |ar| {
        s(
            ar,
            "OpenCircle-Setup-0.2.0-x64.exe",
            "إعداد-OpenCircle-0.2.0.exe",
        )
    };
    let view = move |ar| header::compact(title(ar), (), ());
    let close = SIZE.width - 16.0 - 23.0;
    let regular = move |ar| {
        let status = chip::status(s(ar, "Saved", "تم الحفظ"), chip::Tone::Ok);
        let logo = crate::logo::logo(16);
        header::regular(
            logo,
            s(ar, "Settings", "الإعدادات"),
            status,
            Some(false),
            |_| (),
        )
    };
    let rows = vec![
        row("regular", Act::Rest, regular),
        Row {
            x: Some(close),
            ..row("regular close hover", Act::Hover, regular)
        },
        Row {
            x: Some(close - 46.0),
            ..row("regular max hover", Act::Hover, regular)
        },
        row("compact", Act::Rest, view),
        Row {
            x: Some(close),
            ..row("close hover", Act::Hover, view)
        },
        Row {
            x: Some(close),
            ..row("close pressed", Act::Press, view)
        },
    ];
    sheet("header", SIZE, &rows);
}

#[test]
fn toast_sheet() {
    use toast::{Tone, toast};
    let rows: Vec<_> = [
        ("ok", Tone::Ok),
        ("error", Tone::Error),
        ("neutral", Tone::Neutral),
    ]
    .into_iter()
    .map(|(state, tone)| {
        row(state, Act::Rest, move |ar| {
            toast(s(ar, "Copied", "تم النسخ"), tone, radius::CARD)
        })
    })
    .collect();
    sheet("toast", Size::new(160.0, 48.0), &rows);
}

#[test]
fn panel_frame_sheet() {
    use super::super::icon::Icon;
    let view = |glyph, ar, long: bool| {
        let line =
            || super::super::text::text(Role::NOTE, s(ar, "A refreshed look.", "مظهر جديد."));
        let body: Element<'static, ()> = match long {
            true => iced::widget::column((0..12).map(|_| line().into())).into(),
            false => line().into(),
        };
        let later = button::label(s(ar, "Later", "لاحقاً"));
        let actions = button::button(later, button::Kind::Quiet, Some(()));
        panel_frame::frame(
            glyph,
            "OpenCircle 0.1.2",
            None,
            body,
            actions,
            radius::DRAWER,
            (),
        )
    };
    let rows = vec![
        row("download", Act::Rest, move |ar| {
            view(Icon::Download, ar, false)
        }),
        row("check, long", Act::Rest, move |ar| {
            view(Icon::Check, ar, true)
        }),
    ];
    sheet("panel_frame", Size::new(300.0, 200.0), &rows);
}

/// `panel_frame::chat_frame`, the result card on the overlay: at rest and with its
/// resize grip shown (`hover`), a model pill in the heading.
#[test]
fn panel_frame_card_sheet() {
    use super::super::icon::Icon;
    use iced::Rectangle;
    const CELL: Size = Size::new(300.0, 200.0);
    let view = |grip: bool| {
        move |ar| {
            let header = panel_frame::Header {
                glyph: Icon::Check.glyph(),
                title: s(ar, "Text", "النص"),
                chip: Some("model"),
                menu: false,
                held: false,
                edge: None,
                logo: None,
            };
            let body =
                super::super::text::text(Role::NOTE, s(ar, "A refreshed look.", "مظهر جديد."));
            let footer = button::button(
                button::label(s(ar, "Later", "لاحقاً")),
                button::Kind::Quiet,
                Some(()),
            );
            let at = Rectangle::new(Point::new(4.0, 4.0), Size::new(260.0, 190.0));
            panel_frame::chat_frame(
                header,
                None,
                body,
                Some(footer),
                at,
                Size::new(1920.0, 1080.0),
                grip,
                |_| (),
            )
        }
    };
    let rows = vec![
        row("rest", Act::Rest, view(false)),
        row("resize grip", Act::Rest, view(true)),
    ];
    sheet("panel_frame_card", CELL, &rows);
}

/// `option_list`: the opener (the source's look, the target's in the accent)
/// and an option at rest, under the cursor, current, with a badge; a menu
/// item at rest, under the cursor, keyboard-focused, checked.
#[test]
fn option_list_sheet() {
    use super::super::option_list::{Look, choice, item, opener, option};
    let menu_item = |focused, checked| {
        move |ar| {
            let hint = Some("Alt+Shift+L".to_string());
            item(
                s(ar, "Live translate", "ترجمة حية"),
                checked,
                hint,
                focused,
                (),
            )
        }
    };
    let open = |accent, open| {
        move |ar| {
            let label = s(ar, "English", "العربية").into();
            let _dir = super::super::dir::scope(ar);
            opener(label, accent, open, (140.0, 32.0), ())
        }
    };
    let lang = |look: Look, bold| {
        move |ar| {
            let (name, bold) = match ar {
                true => ("البرتغالية", None),
                false => ("Portuguese", bold),
            };
            let _dir = super::super::dir::scope(ar);
            choice(name, bold, look, 180.0, ())
        }
    };
    let (current, ringed, needs_ai) = (
        Look {
            current: true,
            ..Look::default()
        },
        Look {
            ringed: true,
            ..Look::default()
        },
        Look {
            needs_ai: true,
            ..Look::default()
        },
    );
    let pick = |active, badge: Option<&'static str>| {
        move |ar| {
            option(
                s(ar, "Japanese", "اليابانية").into(),
                badge.map(str::to_string),
                active,
                (160.0, 32.0),
                (),
            )
        }
    };
    let rows = vec![
        row("opener", Act::Rest, open(false, false)),
        row("opener hover", Act::Hover, open(false, false)),
        row("opener target", Act::Rest, open(true, false)),
        row("opener open", Act::Rest, open(false, true)),
        row("opener target open", Act::Rest, open(true, true)),
        row("choice", Act::Rest, lang(Look::default(), None)),
        row("choice current", Act::Rest, lang(current, None)),
        row("choice ringed", Act::Rest, lang(ringed, Some((0, 2)))),
        row("choice needs AI", Act::Hover, lang(needs_ai, None)),
        row("option", Act::Rest, pick(false, None)),
        row("option hover", Act::Hover, pick(false, None)),
        row("option current", Act::Rest, pick(true, None)),
        row("option badge", Act::Rest, pick(false, Some("AI"))),
        row("menu item", Act::Rest, menu_item(false, false)),
        row("menu item hover", Act::Hover, menu_item(false, false)),
        row("menu item focused", Act::Rest, menu_item(true, false)),
        row("menu item checked", Act::Rest, menu_item(false, true)),
    ];
    sheet("option_list", Size::new(200.0, 44.0), &rows);
}

/// `confirm_card`: the card at rest (Reset all settings), with the "Don't ask again" tick off and
/// on, the action under the cursor.
#[test]
fn confirm_card_sheet() {
    use super::super::confirm_card::{Action, Check, card};
    use super::super::icon::Icon;
    let make = |tick: Option<bool>| {
        move |ar| {
            let _dir = super::super::dir::scope(ar);
            card(
                s(ar, "Move to Trash?", "النقل إلى سلة المهملات؟"),
                Action {
                    glyph: Icon::Trash,
                    danger: true,
                    name: s(ar, "Move to Trash", "نقل إلى سلة المهملات").into(),
                    line: s(ar, "On this PC · restore for 30 days", "على هذا الحاسوب").into(),
                    on_press: (),
                },
                tick.map(|on| Check {
                    label: s(ar, "Don't ask again", "عدم السؤال مرة أخرى"),
                    on,
                    on_press: (),
                }),
                s(ar, "Cancel", "إلغاء"),
                (),
            )
        }
    };
    let rows = vec![
        row("card", Act::Rest, make(None)),
        row("card hover", Act::Hover, make(None)),
        row("card tick off", Act::Rest, make(Some(false))),
        row("card tick on", Act::Rest, make(Some(true))),
    ];
    sheet("confirm_card", Size::new(360.0, 150.0), &rows);
}

/// `spinner`: the logo at 24 px at full opacity, a quarter and half way
/// through a pulse (half = dimmest), still (reduced motion), and the chat's thinking row.
#[test]
fn spinner_sheet() {
    use super::super::spinner::{spinner, thinking};
    let logo = || crate::logo::logo(24);
    let rows = vec![
        row("turn 0", Act::Rest, move |_| {
            spinner(logo(), 24.0, 0.0, false)
        }),
        row("turn 1/4", Act::Rest, move |_| {
            spinner(logo(), 24.0, 0.25, false)
        }),
        row("turn 1/2", Act::Rest, move |_| {
            spinner(logo(), 24.0, 0.5, false)
        }),
        row("still", Act::Rest, move |_| {
            spinner(logo(), 24.0, 0.5, true)
        }),
        row("thinking", Act::Rest, move |ar| {
            thinking(logo(), 0.25, false, s(ar, "Thinking…", "يفكر…"))
        }),
    ];
    sheet("spinner", Size::new(200.0, 44.0), &rows);
}

/// `loading_ring`: at the start of its turn, half way round, and still (reduced motion).
#[test]
fn loading_ring_sheet() {
    use super::super::loading_ring::loading_ring;
    let rows = vec![
        row("start", Act::Rest, |_| loading_ring(0.0, false)),
        row("half", Act::Rest, |_| loading_ring(0.5, false)),
        row("still", Act::Rest, |_| loading_ring(0.5, true)),
    ];
    sheet("loading_ring", Size::new(120.0, 88.0), &rows);
}

/// `logo`: the themed logo at 16, 24 and 64 px, and in Emerald and Rose
/// (a coloured theme: the cell builds its handle under that theme, then restores).
#[test]
fn logo_sheet() {
    use super::super::logo::logo;
    let under = |id: &'static str| {
        move |_| {
            let prev = themes::base();
            themes::set(themes::THEMES.into_iter().find(|t| t.id == id).unwrap());
            let handle = logo(40);
            themes::set(prev);
            iced::widget::image(handle).width(40).height(40).into()
        }
    };
    let rows = vec![
        row("16 px", Act::Rest, |_| {
            iced::widget::image(logo(16)).width(16).height(16).into()
        }),
        row("24 px", Act::Rest, |_| {
            iced::widget::image(logo(24)).width(24).height(24).into()
        }),
        row("64 px", Act::Rest, |_| {
            iced::widget::image(logo(64)).width(64).height(64).into()
        }),
        row("emerald", Act::Rest, under("emerald")),
        row("rose", Act::Rest, under("rose")),
    ];
    sheet("logo", Size::new(200.0, 72.0), &rows);
}

#[test]
fn grip_sheet() {
    use super::super::grip::{grip, small};
    let rows = vec![
        row("rest", Act::Rest, |_| grip(())),
        row("hover", Act::Hover, |_| grip(())),
        row("small", Act::Rest, |_| small(())),
    ];
    sheet("grip", Size::new(80.0, 36.0), &rows);
}

#[test]
fn icon_button_sheet() {
    use super::super::icon_button::{State, icon_button};
    const LIVE: char = '\u{e145}';
    let view = |active, focused, live: bool| {
        move |_| icon_button(LIVE, State { active, focused }, live.then_some(()))
    };
    let rows = vec![
        row("rest", Act::Rest, view(false, false, true)),
        row("hover", Act::Hover, view(false, false, true)),
        row("pressed", Act::Press, view(false, false, true)),
        row("active", Act::Rest, view(true, false, true)),
        row("focused", Act::Rest, view(false, true, true)),
        row("disabled", Act::Rest, view(false, false, false)),
    ];
    sheet("icon_button", Size::new(80.0, 44.0), &rows);
}

/// `button::compact`, the bar's pills (a sheet of its own).
#[test]
fn button_compact_sheet() {
    use button::compact;
    const GLYPH: char = '\u{e103}'; // lucide "languages"
    let view = |active, focused, live: bool| {
        move |ar| {
            let label = Some(s(ar, "Translate", "ترجمة"));
            compact(GLYPH, label, 104.0, (active, focused), live.then_some(()))
        }
    };
    let rows = vec![
        row("rest", Act::Rest, view(false, false, true)),
        row("hover", Act::Hover, view(false, false, true)),
        row("pressed", Act::Press, view(false, false, true)),
        row("active", Act::Rest, view(true, false, true)),
        row("focused", Act::Rest, view(false, true, true)),
        row("disabled", Act::Rest, view(false, false, false)),
        row("icon only", Act::Rest, |_| {
            compact(GLYPH, None, 36.0, (false, false), Some(()))
        }),
    ];
    sheet("button_compact", Size::new(160.0, 44.0), &rows);
}

/// `field::slots` with its logo, Include screen switch and badge (the bar's
/// AI field); typed: the switch off.
#[test]
fn field_slots_sheet() {
    use field::{badge_ready, logo, slots, toggle};
    let view = |typed: bool, focused| {
        move |ar| {
            let parts = (
                logo(crate::logo::logo(16), false, ()),
                field::pair(
                    toggle(super::super::icon::Icon::Screen, !typed, false, ()),
                    badge_ready("AI", false, false, ()),
                ),
            );
            let hint = s(ar, "Ask AI about your screen…", "اسأل عن شاشتك…");
            let value = match typed {
                true => s(ar, "What is this error?", "ما هذا الخطأ؟"),
                false => "",
            };
            slots("gallery", hint, value, |_| (), (), 244.0, focused, parts)
        }
    };
    let rows = vec![
        row("rest", Act::Rest, view(false, false)),
        row("hover", Act::Hover, view(false, false)),
        row("focused", Act::Rest, view(false, true)),
        row("typed", Act::Rest, view(true, true)),
    ];
    sheet("field_slots", Size::new(276.0, 44.0), &rows);
}

/// `chip::action`, a chip that acts (the QR code's).
#[test]
fn chip_action_sheet() {
    let view = |ar| chip::action(s(ar, "Open link · example.com", "افتح الرابط").into(), ());
    let rows = vec![row("rest", Act::Rest, view), row("hover", Act::Hover, view)];
    sheet("chip_action", Size::new(220.0, 44.0), &rows);
}

#[test]
fn keycap_sheet() {
    use super::super::keycap::keycap;
    use iced::widget::row as line;
    let rows = vec![row("keys", Act::Rest, |ar| {
        line![keycap("Ctrl"), keycap(s(ar, "Space", "مسافة"))]
            .spacing(5)
            .into()
    })];
    sheet("keycap", Size::new(200.0, 40.0), &rows);
}

#[test]
fn dropdown_sheet() {
    use super::super::dropdown::dropdown;
    const LATIN: [&str; 2] = ["Arabic", "English"];
    const ARABIC: [&str; 2] = ["العربية", "الإنجليزية"];
    let view = |ar: bool| {
        let options: &'static [&'static str] = if ar { &ARABIC } else { &LATIN };
        dropdown(options, Some(options[0]), "", |_| ())
    };
    let rows = vec![
        row("rest", Act::Rest, view),
        row("hover", Act::Hover, view),
        row("nothing chosen", Act::Rest, |ar| {
            dropdown(&LATIN, None, s(ar, "Choose", "اختر"), |_| ())
        }),
    ];
    sheet("dropdown", Size::new(332.0, 48.0), &rows);
}

/// The keyboard's focus (`kit::focus`: a soft background) on each kind of
/// control: the same look everywhere, right to left too (the Arabic column is
/// mirrored).
#[test]
fn focus_sheet() {
    use super::super::{dir, dropdown::dropdown, segmented, setting_row, slider};
    const LATIN: [&str; 2] = ["Arabic", "English"];
    const ARABIC: [&str; 2] = ["العربية", "الإنجليزية"];
    let rows = vec![
        row("button", Act::Tab, |ar| {
            let _d = dir::scope(ar);
            setting_row::action(
                s(ar, "Check now", "تحقق الآن"),
                button::Kind::Elevated,
                Some(()),
            )
        }),
        row("cta", Act::Tab, |ar| {
            let _d = dir::scope(ar);
            button::button(
                button::cta_label(s(ar, "Install", "تثبيت"), None),
                button::Kind::Accent,
                Some(()),
            )
        }),
        row("off / on", Act::Tab, |ar| {
            let _d = dir::scope(ar);
            segmented::boolean(
                s(ar, "Switch", "مفتاح"),
                [s(ar, "Off", "إيقاف"), s(ar, "On", "تشغيل")],
                true,
                |_| (),
            )
        }),
        row("dropdown", Act::Tab, |ar| {
            let _d = dir::scope(ar);
            let options: &'static [&'static str] = if ar { &ARABIC } else { &LATIN };
            dropdown(options, Some(options[0]), "", |_| ())
        }),
        row("slider", Act::Tab, |ar| {
            let _d = dir::scope(ar);
            slider::slider(0..=100, 40, " %", |_| ())
        }),
    ];
    sheet("focus", Size::new(340.0, 56.0), &rows);
}

#[test]
fn slider_sheet() {
    use super::super::slider::slider;
    let rows = vec![
        row("rest", Act::Rest, |_| slider(0..=100, 40, " %", |_| ())),
        row("hover", Act::Hover, |_| slider(0..=100, 40, " %", |_| ())),
        row("full", Act::Rest, |_| slider(0..=100, 100, " %", |_| ())),
    ];
    sheet("slider", Size::new(252.0, 40.0), &rows);
}

#[test]
fn colour_sheet() {
    use super::super::colour::{recent, swatch};
    use iced::Color;
    const RED: Color = Color::from_rgb(0.94, 0.27, 0.27);
    let rows = vec![
        row("swatch", Act::Rest, |_| swatch(RED, false, Some(()))),
        row("hover", Act::Hover, |_| swatch(RED, false, Some(()))),
        row("open", Act::Rest, |_| swatch(RED, true, Some(()))),
        row("recent", Act::Rest, |_| {
            recent(&[[59, 130, 246], [239, 68, 68], [255; 3], [0; 3]], |_| ())
        }),
    ];
    sheet("colour", Size::new(220.0, 110.0), &rows);
}

#[test]
fn colour_picker_sheet() {
    use super::super::colour_picker::{Hsv, Picker, view};
    use iced::Color;
    use std::rc::Rc;
    static PRESETS: [Color; 6] = [
        Color::from_rgb8(0xff, 0x3b, 0x30),
        Color::from_rgb8(0xff, 0x95, 0x00),
        Color::from_rgb8(0xff, 0xd6, 0x0a),
        Color::from_rgb8(0x34, 0xc7, 0x59),
        Color::from_rgb8(0x0a, 0x84, 0xff),
        Color::from_rgb8(0x1c, 0x1c, 0x1e),
    ];
    let picker = |recent: Vec<[u8; 3]>| -> Element<'static, ()> {
        view(Picker {
            hsv: Hsv {
                h: 212.0,
                s: 0.82,
                v: 0.96,
            },
            old: Color::from_rgb8(0xff, 0x95, 0x00),
            hex: "#2C8AF5",
            presets: &PRESETS,
            recent,
            eyedropper: None,
            recent_label: "Recent",
            on_hsv: Rc::new(|_| ()),
            done: (),
            on_set: Rc::new(|_| ()),
            on_rgb: Rc::new(|_| ()),
            on_hex: Rc::new(|_| ()),
        })
    };
    let rows = vec![
        row("recent", Act::Rest, move |_| {
            picker(vec![[59, 130, 246], [239, 68, 68], [255; 3]])
        }),
        row("none yet", Act::Rest, move |_| picker(vec![])),
    ];
    sheet("colour_picker", Size::new(264.0, 330.0), &rows);
}

/// `field::input`, the design's `.oc-input` (Settings' URL, model and key).
#[test]
fn field_input_sheet() {
    use field::input;
    let value = |ar| s(ar, "https://api.openai.com/v1", "نموذج محلي");
    let rows = vec![
        row("rest", Act::Rest, move |ar| {
            input("", value(ar), true, false).on_input(|_| ()).into()
        }),
        row("placeholder", Act::Rest, move |ar| {
            let hint = s(ar, "Paste your API key", "الصق مفتاحك");
            input(hint, "", false, false).on_input(|_| ()).into()
        }),
        row("focused", Act::Click, move |ar| {
            input("", value(ar), true, false).on_input(|_| ()).into()
        }),
        row("invalid", Act::Rest, move |ar| {
            input("", value(ar), true, true).on_input(|_| ()).into()
        }),
        row("read-only", Act::Rest, |ar| {
            input("", s(ar, "Saved in your keyring", "محفوظ"), false, false).into()
        }),
    ];
    sheet("field_input", Size::new(260.0, 44.0), &rows);
}

/// `text_area`, the AI chat's composer box: empty with its controls row, one
/// line, focused, seven lines (it stops growing at five and scrolls), and with
/// the attached screen's chip over the field.
#[test]
fn text_area_sheet() {
    use super::super::text_area::text_area;
    use iced::widget::text_editor::Content;
    // the rows draw again per theme: the text lives as long as the test
    fn content(text: String) -> &'static Content {
        Box::leak(Box::new(Content::with_text(&text)))
    }
    fn line(ar: bool) -> &'static str {
        s(ar, "What does this error mean?", "ماذا يعني هذا الخطأ؟")
    }
    let many = |ar: bool| {
        (1..=7)
            .map(|i| format!("{} {i}", line(ar)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let controls = |ar: bool| -> Element<'static, ()> {
        iced::widget::row![
            button::switch(s(ar, "Include screen", "تضمين الشاشة"), true, ()),
            iced::widget::space::horizontal(),
            button::compact(
                '\u{e04e}',
                None,
                button::COMPACT_H,
                (false, false),
                Some(())
            ),
        ]
        .align_y(iced::Center)
        .into()
    };
    let rows = vec![
        row("placeholder", Act::Rest, move |ar| {
            let hint = s(ar, "Message OpenCircle AI…", "راسل OpenCircle AI…");
            text_area(
                "t",
                hint,
                content(String::new()),
                |_| (),
                (),
                None,
                controls(ar),
                (),
            )
        }),
        row("one line", Act::Rest, move |ar| {
            let text = content(line(ar).into());
            text_area("t", "", text, |_| (), (), None, controls(ar), ())
        }),
        row("focused", Act::Click, move |ar| {
            let text = content(line(ar).into());
            text_area("t", "", text, |_| (), (), None, controls(ar), ())
        }),
        row("seven lines", Act::Rest, move |ar| {
            text_area(
                "t",
                "",
                content(many(ar)),
                |_| (),
                (),
                None,
                controls(ar),
                (),
            )
        }),
        row("attached", Act::Rest, move |ar| {
            let label = s(ar, "Screen selection attached", "تحديد الشاشة مرفق");
            let chip = chip::attached("UI", label, "420×260 px".into());
            text_area(
                "t",
                "",
                content(line(ar).into()),
                |_| (),
                (),
                Some(chip),
                controls(ar),
                (),
            )
        }),
    ];
    sheet("text_area", Size::new(340.0, 230.0), &rows);
}

/// `tooltip::hint`: the hint pill under an icon button, shown while hovered.
#[test]
fn tooltip_sheet() {
    use super::super::icon_button::{State, icon_button};
    use super::super::tooltip::{Why, hint};
    use iced::widget::tooltip::Position;
    const COPY: char = '\u{e0a2}';
    let view = |ar| {
        let button = icon_button(COPY, State::default(), Some(()));
        let label = s(ar, "Copy", "نسخ");
        let hinted = hint(button, label, Why::Keys("Ctrl+C"), Position::Bottom);
        // the cursor sits mid-cell: the button there, its pill below
        let top = iced::Padding::ZERO.top(48);
        container(hinted)
            .center_x(Fill)
            .height(Fill)
            .padding(top)
            .into()
    };
    let rows = vec![row("rest", Act::Rest, view), row("hover", Act::Hover, view)];
    sheet("tooltip", Size::new(180.0, 130.0), &rows);
}

/// The selection's parts (`docs/specs/selection.md`): a tile's ring, check and hover check, the
/// check box, the glass words in a bar, and the dragged rectangle.
#[test]
fn selection_sheet() {
    use crate::anim::{Look, Pick, Reactive};
    use crate::glass_words::{self, Tone};
    let tile = |selecting: bool, selected: bool, hover: Option<f32>| -> Element<'static, ()> {
        let pic = container(iced::widget::Space::new().width(120).height(64))
            .style(|_| container::Style::default().background(c().hover));
        let mut r = Reactive::new(pic, Look::MEDIA).radius(6.0).pick(Pick {
            selecting,
            selected,
            ring: true,
            press: (),
        });
        if let Some(h) = hover {
            r = r.posed(h);
        }
        r.into()
    };
    let rows = vec![
        row("ring", Act::Rest, move |_| tile(true, false, None)),
        row("selected", Act::Rest, move |_| tile(true, true, None)),
        row("hover check", Act::Rest, move |_| {
            tile(false, false, Some(1.0))
        }),
        row("check box", Act::Rest, |ar| {
            crate::checkbox::checkbox(s(ar, "Don't ask again", "عدم السؤال مجددًا"), false, ())
        }),
        row("check box on", Act::Rest, |ar| {
            crate::checkbox::checkbox(s(ar, "Don't ask again", "عدم السؤال مجددًا"), true, ())
        }),
        row("glass words", Act::Rest, |ar| {
            crate::chrome::bar(vec![vec![
                glass_words::word(s(ar, "Favorite", "تفضيل"), Tone::Plain, ()),
                glass_words::word(s(ar, "Trash", "السلة"), Tone::Danger, ()),
                glass_words::close(()),
            ]])
        }),
        row("drag", Act::Rest, |_| {
            crate::drag_area::area(
                container(iced::widget::Space::new().width(160).height(64)),
                Some((Point::new(20.0, 8.0), Point::new(120.0, 52.0))),
                |_| (),
            )
        }),
    ];
    sheet("selection", Size::new(200.0, 80.0), &rows);
}

/// `button::dot`: a control minimised to a dot (the live controller).
#[test]
fn button_dot_sheet() {
    let rows = vec![
        row("rest", Act::Rest, |_| button::dot(28.0, ())),
        row("hover", Act::Hover, |_| button::dot(28.0, ())),
        row("pressed", Act::Press, |_| button::dot(28.0, ())),
    ];
    sheet("button_dot", Size::new(80.0, 44.0), &rows);
}

/// `key_hint`: Snip's freeze hint and its keyboard hint, Latin and Arabic (RTL).
#[test]
fn key_hint_sheet() {
    use super::super::key_hint::key_hint;
    let rows = vec![
        row("freeze", Act::Rest, |ar| {
            let groups = [
                (None, s(ar, "Click a window", "انقر على نافذة")),
                (None, s(ar, "Drag an area", "اسحب لتحديد منطقة")),
                (Some("Enter"), s(ar, "Full screen", "ملء الشاشة")),
                (Some("Esc"), s(ar, "Cancel", "إلغاء")),
            ];
            let _d = super::super::dir::scope(ar);
            key_hint(&groups)
        }),
        row("keyboard", Act::Rest, |ar| {
            let groups = [
                (Some("← ↑ → ↓"), s(ar, "1 px", "1 بكسل")),
                (Some("Shift"), s(ar, "10 px", "10 بكسل")),
                (Some("Ctrl"), s(ar, "Resize", "تغيير الحجم")),
                (Some("Enter"), s(ar, "Copy", "نسخ")),
            ];
            let _d = super::super::dir::scope(ar);
            key_hint(&groups)
        }),
    ];
    sheet("key_hint", Size::new(520.0, 52.0), &rows);
}

/// Snip's chips: the size readout (at rest, live, snapped) and the hover
/// info chip (a window, an element).
#[test]
fn chip_snip_sheet() {
    const LADDER: [&str; 3] = ["Element", "Window", "Screen"];
    let rows = vec![
        row("readout", Act::Rest, |_| {
            chip::readout("688 × 360".into(), false, None)
        }),
        row("  live", Act::Rest, |_| {
            chip::readout("748 × 400".into(), true, None)
        }),
        row("  snapped", Act::Rest, |ar| {
            chip::readout("520 × 300".into(), false, Some(s(ar, "Snapped", "ملتصق")))
        }),
        row("info window", Act::Rest, |ar| {
            let title = s(ar, "Field Notes — Night skies", "ملاحظات ميدانية");
            chip::info("Window", Some(title.into()), "700 × 520".into(), &LADDER, 1)
        }),
        row("info element", Act::Rest, |_| {
            chip::info("Element", None, "330 × 180".into(), &LADDER, 0)
        }),
    ];
    sheet("chip_snip", Size::new(500.0, 46.0), &rows);
}

/// `button::tool`: Snip's Copy (Accent) and Save (Elevated), icon-only:
/// rest, hover, pressed, Tab's focus.
#[test]
fn button_tool_sheet() {
    use button::Kind;
    let mut rows = Vec::new();
    for (name, kind, glyph) in [
        ("copy", Kind::Accent, '\u{e0a2}'),
        ("save", Kind::Elevated, '\u{e0b6}'),
    ] {
        for (state, act, focused) in [
            (name, Act::Rest, false),
            ("  hover", Act::Hover, false),
            ("  pressed", Act::Press, false),
            ("  focused", Act::Rest, true),
        ] {
            rows.push(row(state, act, move |_| {
                button::tool(glyph, kind, focused, Some(()))
            }));
        }
    }
    // labelled (the Steps strip's Copy all, Snip's Add step N): rest, hover, dimmed
    for (state, act, on) in [
        ("labelled", Act::Rest, true),
        ("  hover", Act::Hover, true),
        ("  dimmed", Act::Rest, false),
    ] {
        rows.push(row(state, act, move |ar| {
            let label = s(ar, "Add step 2", "أضف الخطوة 2");
            button::labelled(
                '\u{e23e}',
                label,
                112.0,
                Kind::Accent,
                false,
                on.then_some(()),
            )
        }));
    }
    sheet("button_tool", Size::new(120.0, 48.0), &rows);
}

/// `button::toggle`: on, off, under the cursor, dimmed (does not apply).
#[test]
fn button_toggle_sheet() {
    let rows = vec![
        row("on", Act::Rest, |_| button::toggle(true, Some(()))),
        row("off", Act::Rest, |_| button::toggle(false, Some(()))),
        row("  hover", Act::Hover, |_| button::toggle(false, Some(()))),
        row("  focus", Act::Tab, |_| button::toggle(false, Some(()))),
        row("dimmed", Act::Rest, |_| button::toggle(false, None::<()>)),
    ];
    sheet("button_toggle", Size::new(120.0, 40.0), &rows);
}

/// Snip's toolbar parts: the size chip (drag the picture out: rest, under
/// the cursor, live), the presets (dots, letters, dimmed), the bare slider,
/// More's rows (rest, keyboard row, dimmed) and the panel surface.
#[test]
fn snip_toolbar_parts_sheet() {
    use super::super::{option_list, slider};
    let rows = vec![
        row("size chip", Act::Rest, |_| {
            chip::size_pill("688 × 330".into(), false, ())
        }),
        row("  hover", Act::Hover, |_| {
            chip::size_pill("688 × 330".into(), false, ())
        }),
        row("  live", Act::Rest, |_| {
            chip::size_pill("748 × 400".into(), true, ())
        }),
        row("presets", Act::Rest, |_| {
            segmented::presets(Some(1), None, false, |_| ())
        }),
        row("  letters", Act::Rest, |_| {
            segmented::presets(Some(0), Some("A"), false, |_| ())
        }),
        row("  dimmed", Act::Rest, |_| {
            segmented::presets(None, None, true, |_| ())
        }),
        row("slider", Act::Rest, |_| {
            slider::bare(1..=32, 5, 110.0, false, |_| ())
        }),
        row("  dimmed", Act::Rest, |_| {
            slider::bare(1..=32, 5, 110.0, true, |_| ())
        }),
        row("menu row", Act::Rest, |ar| {
            menu_row(ar, "Pin to screen", "تثبيت", &["Ctrl", "P"], Look::Rest)
        }),
        row("  keyboard", Act::Rest, |ar| {
            menu_row(ar, "Pin to screen", "تثبيت", &["Ctrl", "P"], Look::Keyboard)
        }),
        row("  dimmed", Act::Rest, |ar| {
            menu_row(ar, "Long capture", "لقطة طويلة", &[], Look::Dimmed)
        }),
        row("  reading", Act::Rest, |ar| {
            menu_row(ar, "Copy text", "نسخ النص", &[], Look::Reading)
        }),
        row("  external mark", Act::Rest, |ar| {
            menu_row(
                ar,
                "Ask AI",
                "اسأل",
                &["Ctrl", "Shift", "E"],
                Look::External,
            )
        }),
        row("  three keys, dimmed", Act::Rest, |ar| {
            menu_row(
                ar,
                "Translate",
                "ترجمة",
                &["Ctrl", "Shift", "T"],
                Look::Dimmed,
            )
        }),
        row("menu foot", Act::Rest, |ar| {
            let _d = super::super::dir::scope(ar);
            option_list::action_menu(
                268.0,
                vec![menu_row(
                    ar,
                    "Copy text",
                    "نسخ النص",
                    &["Ctrl", "Shift", "X"],
                    Look::Dimmed,
                )],
                Some(option_list::foot(s(
                    ar,
                    "No text found in this area",
                    "لا يوجد نص في هذه المنطقة",
                ))),
            )
        }),
        row("panel", Act::Rest, |ar| {
            surface::panel(super::super::text::text(Role::NOTE, s(ar, "Panel", "لوحة"))).into()
        }),
    ];
    sheet("snip_toolbar_parts", Size::new(300.0, 80.0), &rows);
}

/// How a gallery menu row shows (`menu_row`).
#[derive(Clone, Copy)]
enum Look {
    Rest,
    Keyboard,
    Dimmed,
    Reading,
    External,
}

/// A More-menu row for the gallery sheet.
fn menu_row(
    ar: bool,
    latin: &'static str,
    arabic: &'static str,
    keys: &[&str],
    look: Look,
) -> Element<'static, ()> {
    use super::super::option_list;
    let _d = super::super::dir::scope(ar);
    option_list::action(option_list::ActionRow {
        lead: match look {
            Look::External => option_list::logo_mark(16),
            _ => option_list::glyph('\u{e258}', false),
        },
        label: s(ar, latin, arabic),
        external: matches!(look, Look::External),
        caps: keys.iter().map(|k| k.to_string()).collect(),
        reading: matches!(look, Look::Reading),
        focused: matches!(look, Look::Keyboard),
        press: (!matches!(look, Look::Dimmed)).then_some(()),
    })
}

#[test]
fn dotted_sheet() {
    use crate::dotted::dotted;
    let rows = vec![row("a name", Act::Rest, |_| {
        iced::widget::row![
            crate::text::sub(Role::NOTE, "We must reach "),
            dotted(crate::text::text(Role::NOTE, "Vyrnhold")),
            crate::text::sub(Role::NOTE, " now"),
        ]
        .into()
    })];
    sheet("dotted", Size::new(240.0, 36.0), &rows);
}

#[test]
fn glow_sheet() {
    use crate::glow::glow;
    let rows = vec![
        row("the logo's halo", Act::Rest, |_| {
            let logo = container(
                iced::widget::image(crate::logo::logo(64))
                    .width(64)
                    .height(64),
            )
            .center(Fill);
            glow(logo, 0.18, 60.0, 65.0)
        }),
        row("a round photo in its ring", Act::Rest, |_| {
            container(crate::chip::avatar_ring(crate::logo::logo(36), 36.0))
                .center(Fill)
                .into()
        }),
    ];
    sheet("glow", Size::new(200.0, 130.0), &rows);
}

#[test]
fn table_sheet() {
    use crate::table;
    let rows = vec![row("hot / rest", Act::Rest, |_| {
        let cell = |hot| {
            table::row(
                iced::widget::row![
                    crate::text::text(Role::NOTE, "Vyrnhold"),
                    iced::widget::space::horizontal(),
                    table::cross(hot, ())
                ]
                .align_y(iced::Center),
                hot,
            )
        };
        table::table(
            crate::text::muted(Role::NOTE, "On screen").into(),
            vec![cell(true), cell(false)],
        )
    })];
    sheet("table", Size::new(240.0, 150.0), &rows);
}

/// `option_bar`: Studio's options bar: groups of 28 px cells in one 32 px
/// control, split by a hairline; a picked colour and size dot, a dimmed cell,
/// the accent Done group.
#[test]
fn option_bar_sheet() {
    use super::super::option_bar::{
        accent_cell, caption, dot, glyph_cell, group, hairline, swatch, text_cell, value,
    };
    use iced::widget::row as line;
    let bar = |ar: bool| {
        let colours = group(
            vec![
                swatch(iced::Color::from_rgb8(239, 68, 68), true, Some(())),
                swatch(iced::Color::from_rgb8(10, 132, 255), false, Some(())),
                swatch(iced::Color::from_rgb8(34, 197, 94), false, Some(())),
            ],
            false,
        );
        let size = group(
            vec![
                caption(s(ar, "Size", "الحجم")),
                dot(0, false, Some(())),
                dot(1, true, Some(())),
                dot(2, false, Some(())),
                value("5 px".into()),
            ],
            false,
        );
        let toggles = group(
            vec![
                text_cell(s(ar, "Outline", "حدود"), true, Some(())),
                text_cell(s(ar, "Fill", "تعبئة"), false, None),
                glyph_cell('\u{e140}', false, Some(())),
            ],
            false,
        );
        let done = group(vec![accent_cell(s(ar, "Done", "تم"), Some(()))], true);
        line![
            colours,
            hairline(),
            size,
            hairline(),
            toggles,
            hairline(),
            done
        ]
        .spacing(8)
        .align_y(iced::Center)
        .into()
    };
    let rows = vec![row("rest", Act::Rest, bar), row("hover", Act::Hover, bar)];
    sheet("option_bar", Size::new(560.0, 56.0), &rows);
}

/// `side_panel`: the menu bar's openers (rest, open).
#[test]
fn side_panel_sheet() {
    use super::super::side_panel::menu_opener;
    let rows = vec![
        row("opener", Act::Rest, |ar| {
            menu_opener(s(ar, "File", "ملف"), false, (), None)
        }),
        row("opener open", Act::Rest, |ar| {
            menu_opener(s(ar, "File", "ملف"), true, (), None)
        }),
    ];
    sheet("side_panel", Size::new(240.0, 40.0), &rows);
}

/// `popover`: a card hung from a corner of its base.
#[test]
fn popover_sheet() {
    use super::super::popover::{Corner, over};
    let base = || container(text("")).width(Fill).height(Fill);
    let rows = vec![
        row("top end", Act::Rest, move |ar| {
            let body = super::super::text::text(Role::CONTROL, s(ar, "Position", "الموضع"));
            over(
                base().into(),
                body.into(),
                Corner::TopEnd,
                iced::Padding::new(6.0),
                (),
            )
        }),
        row("bottom start", Act::Rest, move |_ar| {
            let body = super::super::text::text(Role::CONTROL, "640 × 400");
            over(
                base().into(),
                body.into(),
                Corner::BottomStart,
                iced::Padding::new(6.0),
                (),
            )
        }),
    ];
    sheet("popover", Size::new(200.0, 90.0), &rows);
}

/// `slide_over`: the end-edge panel, with and without its scrim.
#[test]
fn slide_over_sheet() {
    use super::super::slide_over::{Scrim, over};
    let rows: Vec<_> = [("no scrim", Scrim::None), ("scrim", Scrim::Closes)]
        .into_iter()
        .map(|(state, scrim)| {
            row(state, Act::Rest, move |ar| {
                let base = container(text("")).width(Fill).height(Fill);
                let body = super::super::text::text(Role::CONTROL, s(ar, "Cut out", "قص الخلفية"));
                over(
                    base.into(),
                    s(ar, "Cut out", "قص الخلفية"),
                    body.into(),
                    (),
                    scrim,
                    0.0,
                )
            })
        })
        .collect();
    sheet("slide_over", Size::new(200.0, 120.0), &rows);
}

/// `slide_pages`: two pages of one panel, at rest on each and halfway (a slide).
#[test]
fn slide_pages_sheet() {
    use super::super::slide_pages::pages;
    let rows: Vec<_> = [("first", 0.0), ("halfway", 0.5), ("second", 1.0)]
        .into_iter()
        .map(|(state, t)| {
            row(state, Act::Rest, move |ar| {
                let page = |en: &'static str, a: &'static str| {
                    super::super::text::text(Role::CONTROL, s(ar, en, a))
                };
                pages(
                    page("Steps", "الخطوات").into(),
                    page("Export", "تصدير").into(),
                    120.0,
                    t,
                    ar,
                )
            })
        })
        .collect();
    sheet("slide_pages", Size::new(160.0, 90.0), &rows);
}

/// `edge_slide`: a panel coming in over its window (out, halfway, in) and the closed panel's
/// handle (with and without a count).
#[test]
fn edge_slide_sheet() {
    use super::super::edge_slide::{handle, slide_in};
    let mut rows: Vec<_> = [("out", 0.0), ("halfway", 0.5), ("in", 1.0)]
        .into_iter()
        .map(|(state, t)| {
            row(state, Act::Rest, move |ar| {
                let page = super::super::text::text(Role::CONTROL, s(ar, "Steps", "الخطوات"));
                slide_in(page.into(), 90.0, t, !ar)
            })
        })
        .collect();
    for (state, count) in [("handle", 0), ("handle, 4", 4)] {
        rows.push(row(state, Act::Rest, move |ar| handle(count, ar, ())));
    }
    sheet("edge_slide", Size::new(130.0, 90.0), &rows);
}

/// `modal`: the dialog card over a dimmed window, with its header and X.
#[test]
fn modal_sheet() {
    use super::super::modal::{header, over, pad};
    let rows = vec![row("question", Act::Rest, move |ar| {
        let base = container(text("")).width(Fill).height(Fill);
        let body = pad(vec![
            header(s(ar, "Save the changes?", "حفظ التغييرات؟"), None, ()),
            super::super::text::text(Role::CONTROL, s(ar, "Your drawings", "رسوماتك")).into(),
        ]);
        over(base.into(), body, 160.0, ())
    })];
    sheet("modal", Size::new(200.0, 140.0), &rows);
}

/// Settings round 2: the floating card, the sidebar card (open and collapsed), a page's header, a
/// section, the choice cards and the search card.
#[test]
fn floating_card_sheet() {
    let rows = vec![row("rest", Act::Rest, |ar| {
        floating_card::floating_card(
            iced::widget::container(super::super::text::text(
                Role::ROW_TITLE,
                s(ar, "A card on the pane", "بطاقة على اللوح"),
            ))
            .padding(16),
        )
        .into()
    })];
    sheet("floating_card", Size::new(260.0, 90.0), &rows);
}

#[test]
fn nav_card_sheet() {
    let view = |active: usize, collapsed: bool| {
        move |ar| {
            let items = [
                nav_card::Entry {
                    label: s(ar, "General", "عام"),
                    glyph: '\u{e157}',
                    tail: None,
                    group: 0,
                },
                nav_card::Entry {
                    label: s(ar, "Snip", "لقطة الشاشة"),
                    glyph: '\u{e151}',
                    tail: None,
                    group: 1,
                },
                nav_card::Entry {
                    label: s(ar, "Labs", "ميزات تجريبية"),
                    glyph: '\u{e0da}',
                    tail: Some(s(ar, "Exp", "تجريبي")),
                    group: 2,
                },
            ];
            let foot = |label, glyph, keys: &'static [&'static str]| nav_card::Foot {
                label,
                glyph,
                keys,
                on_press: (),
            };
            nav_card::nav_card(
                &items,
                active,
                collapsed,
                |_| (),
                foot(s(ar, "Report a problem", "الإبلاغ عن مشكلة"), '\u{e0d6}', &[]),
                foot(s(ar, "Collapse", "طي"), '\u{e12d}', &["Ctrl", "B"]),
            )
        }
    };
    let rows = vec![
        row("first", Act::Rest, view(0, false)),
        row("second", Act::Rest, view(1, false)),
        row("collapsed", Act::Rest, view(1, true)),
    ];
    sheet("nav_card", Size::new(280.0, 300.0), &rows);
}

#[test]
fn height_of_sheet() {
    // a bar starting as far down as the heading is tall (the heading itself is not drawn)
    let rows = vec![row("rest", Act::Rest, |ar| {
        iced::widget::column![
            height_of::height_of(
                page_head::page_head(
                    '\u{e157}',
                    s(ar, "General", "عام"),
                    s(ar, "Language and startup.", "اللغة والتشغيل."),
                    None,
                ),
                300.0,
            ),
            container(iced::widget::Space::new().width(Fill).height(8)).style(|_| {
                container::Style {
                    background: Some(c().accent.into()),
                    ..container::Style::default()
                }
            }),
        ]
        .into()
    })];
    sheet("height_of", Size::new(420.0, 90.0), &rows);
}

#[test]
fn page_head_sheet() {
    let rows = vec![row("rest", Act::Rest, |ar| {
        page_head::page_head(
            '\u{e157}',
            s(ar, "General", "عام"),
            s(
                ar,
                "Language, startup, saving and updates.",
                "اللغة والتشغيل والحفظ والتحديثات.",
            ),
            None,
        )
    })];
    sheet("page_head", Size::new(420.0, 70.0), &rows);
}

#[test]
fn section_sheet() {
    let rows = vec![row("rest", Act::Rest, |ar| {
        section::section(Some(s(ar, "Basics", "الأساسيات")), None, || {
            vec![
                setting_row::plain(
                    setting_row::title(s(ar, "App language", "لغة التطبيق")),
                    s(ar, "The language of the windows", "لغة النوافذ"),
                    super::super::text::text(Role::CONTROL, "English"),
                ),
                setting_row::plain(
                    setting_row::title(s(ar, "Welcome tour", "جولة الترحيب")),
                    "",
                    super::super::text::text(Role::CONTROL, "..."),
                ),
            ]
        })
    })];
    sheet("section", Size::new(460.0, 190.0), &rows);
}

#[test]
fn choice_card_sheet() {
    use choice_card::{Choice, Mark, choice_cards};
    let wide = |chosen: usize| {
        move |ar| {
            let options = [
                Choice {
                    mark: Mark::Glyph('\u{e154}'),
                    title: s(ar, "Quick widget", "أداة سريعة"),
                    desc: s(
                        ar,
                        "Mark it up in the small toolbar",
                        "دوّن في الشريط الصغير",
                    ),
                },
                Choice {
                    mark: Mark::Logo,
                    title: s(ar, "Studio", "الاستوديو"),
                    desc: s(
                        ar,
                        "Opens the full editor window",
                        "يفتح نافذة المحرر الكاملة",
                    ),
                },
            ];
            choice_cards(&options, chosen, |_| ())
        }
    };
    let tall = move |ar| {
        let options = [
            Choice {
                mark: Mark::Glyph('\u{e154}'),
                title: s(ar, "Search", "بحث"),
                desc: s(ar, "Opens results", "يفتح النتائج"),
            },
            Choice {
                mark: Mark::Glyph('\u{e197}'),
                title: s(ar, "Copy text", "نسخ النص"),
                desc: s(ar, "Copies the text", "ينسخ النص"),
            },
            Choice {
                mark: Mark::Glyph('\u{e0f9}'),
                title: s(ar, "Copy image", "نسخ الصورة"),
                desc: s(ar, "Copies the picture", "ينسخ الصورة"),
            },
        ];
        choice_cards(&options, 0, |_| ())
    };
    let rows = vec![
        row("two", Act::Rest, wide(0)),
        row("two, second", Act::Rest, wide(1)),
        row("three", Act::Rest, tall),
    ];
    sheet("choice_card", Size::new(520.0, 150.0), &rows);
}

#[test]
fn theme_preview_sheet() {
    use crate::themes::{DAYLIGHT, SAPPHIRE};
    use theme_preview::{mode_card, theme_mini_card};
    let rows = vec![
        row("modes", Act::Rest, |ar| {
            iced::widget::row![
                mode_card(
                    (&DAYLIGHT, &DAYLIGHT),
                    s(ar, "Light", "فاتح"),
                    s(ar, "Always light", "فاتح دائمًا"),
                    false,
                    ()
                ),
                mode_card(
                    (&SAPPHIRE, &SAPPHIRE),
                    s(ar, "Dark", "داكن"),
                    s(ar, "Always dark", "داكن دائمًا"),
                    false,
                    ()
                ),
                mode_card(
                    (&DAYLIGHT, &SAPPHIRE),
                    s(ar, "System", "النظام"),
                    s(ar, "Follows your system", "يتبع نظامك"),
                    true,
                    ()
                ),
            ]
            .spacing(10)
            .into()
        }),
        row("themes", Act::Rest, |ar| {
            iced::widget::row![
                theme_mini_card(&DAYLIGHT, s(ar, "Daylight", "ضوء النهار"), true, ()),
                theme_mini_card(&SAPPHIRE, s(ar, "Sapphire", "ياقوتي"), false, ()),
            ]
            .spacing(10)
            .into()
        }),
    ];
    sheet("theme_preview", Size::new(600.0, 260.0), &rows);
}

#[test]
fn search_card_sheet() {
    use search_card::{Hit, search_card};
    let rows = vec![row("most used", Act::Rest, |ar| {
        let hits = vec![
            Hit {
                glyph: '\u{e157}',
                title: s(ar, "App language", "لغة التطبيق").into(),
                marks: vec![(0, s(ar, "App", "لغة").len())],
                crumb: s(ar, "General", "عام").into(),
                value: Some("English".into()),
                selected: true,
                on_press: (),
            },
            Hit {
                glyph: '\u{e151}',
                title: s(ar, "Snip shortcut", "اختصار اللقطة").into(),
                marks: vec![],
                crumb: s(ar, "Shortcuts", "الاختصارات").into(),
                value: None,
                selected: false,
                on_press: (),
            },
        ];
        search_card(
            Some((
                s(ar, "Most used", "الأكثر استخدامًا"),
                s(ar, "Type to search", "اكتب للبحث"),
            )),
            hits,
            "-",
            (s(ar, "Enter opens", "Enter للفتح"), String::new()),
        )
    })];
    sheet("search_card", Size::new(420.0, 190.0), &rows);
}

/// Lucidra's media surfaces (`media`): stages, scrims, the card over media, the glass pill, the
/// selection ring, the primary button, the Player's dark chrome, over generated photos.
#[test]
fn media_sheet() {
    use super::super::icon::Icon;
    use super::super::media::{self, Stage};
    use super::super::tokens::media as m;
    use super::mock::{self, Scene};
    const W: f32 = 300.0;
    const H: f32 = 200.0;
    fn photo(scene: Scene, seed: u64) -> Element<'static, ()> {
        let px = |v: f32| (v * 2.0) as u32;
        media::cover(mock::handle(scene, px(W), px(H), seed))
    }
    fn label(ar: bool) -> Element<'static, ()> {
        text::text(
            Role::ROW_TITLE,
            s(ar, "IMG_2041.HEIC  3 / 128", "رحلة العقبة.jpg  3 / 128"),
        )
        .color(m::ON_GLASS)
        .into()
    }
    fn on_card(ar: bool) -> Element<'static, ()> {
        media::card(
            dir::row(vec![
                media::primary_button(Icon::Play, Some(())),
                text::text(
                    Role::ROW_TITLE,
                    s(ar, "Episode 3 · The Pass", "الحلقة 3 · الممر"),
                )
                .color(c().text)
                .into(),
            ])
            .spacing(10)
            .align_y(iced::Center),
        )
        .padding(8)
        .into()
    }
    use super::super::{dir, text};
    let rows = vec![
        row("stage theme", Act::Rest, |_| {
            media::stage(
                Stage::Theme,
                container(photo(Scene::Portrait, 3)).width(90).height(H),
            )
        }),
        row("stage checker", Act::Rest, |_| {
            media::stage(Stage::Checker, iced::widget::Space::new())
        }),
        row("transparent glow", Act::Rest, |_| {
            iced::widget::stack![
                media::stage(Stage::Theme, iced::widget::Space::new()),
                crate::glow::window(),
            ]
            .into()
        }),
        row("scrims", Act::Rest, |_| {
            media::scrims(photo(Scene::Mountains, 1), true, true)
        }),
        row("card over photo", Act::Rest, |ar| {
            iced::widget::stack![
                media::scrims(photo(Scene::Mountains, 1), false, true),
                container(on_card(ar))
                    .center_x(Fill)
                    .align_bottom(Fill)
                    .padding(12),
            ]
            .into()
        }),
        row("glass pill", Act::Rest, |ar| {
            iced::widget::stack![
                media::scrims(photo(Scene::Beach, 2), true, false),
                container(media::glass_pill(label(ar)))
                    .center_x(Fill)
                    .padding(12),
            ]
            .into()
        }),
        row("select ring", Act::Rest, |_| {
            media::select_ring(
                container(photo(Scene::Sunset, 4))
                    .width(120)
                    .height(80)
                    .clip(true)
                    .style(|_| {
                        container::Style::default()
                            .border(iced::Border::default().rounded(m::TILE_RADIUS))
                    }),
            )
        }),
        row("primary", Act::Rest, |_| {
            dir::row(vec![
                media::primary_button(Icon::Play, Some(())),
                media::primary_button(Icon::Pause, Some(())),
                media::primary_button(Icon::Play, None),
            ])
            .spacing(12)
            .into()
        }),
        row("primary hover", Act::Hover, |_| {
            media::primary_button(Icon::Pause, Some(()))
        }),
        row("chrome dark", Act::Rest, |ar| {
            iced::widget::stack![
                media::stage(Stage::Video, photo(Scene::CityNight, 5)),
                container(media::chrome_dark(|| on_card(ar)))
                    .center_x(Fill)
                    .align_bottom(Fill)
                    .padding(12),
            ]
            .into()
        }),
    ];
    sheet("media", Size::new(W, H), &rows);
}

/// Lucidra's floating chrome over media (`floating_toolbar`): the Viewer toolbar at rest, hovered,
/// with Tab's focus (shade + accent glyph), dimmed, with toggles on, the edge and top-bar
/// buttons, the title pill and the minimap over a photo.
#[test]
fn floating_toolbar_sheet() {
    use super::super::floating_toolbar::{self as bar, Action};
    use super::super::icon::Icon;
    use super::mock::{self, Scene};
    const W: f32 = 560.0;
    const H: f32 = 84.0;
    fn viewer(ar: bool, live: bool, on: bool) -> Element<'static, ()> {
        // (built as the app builds its chrome: in the chrome's dark colours)
        super::super::media::chrome_dark(move || viewer_bar(ar, live, on))
    }
    fn viewer_bar(ar: bool, live: bool, on: bool) -> Element<'static, ()> {
        let l = live.then_some(());
        bar::toolbar(vec![
            bar::segment(vec![
                bar::action(Action::new(
                    Icon::ZoomOut,
                    s(ar, "Zoom out", "تصغير"),
                    "−",
                    l,
                )),
                bar::readout(if live { "26%".into() } else { "—".into() }, "Zoom", l),
                bar::action(Action::new(Icon::ZoomIn, s(ar, "Zoom in", "تكبير"), "+", l)),
            ]),
            bar::segment(vec![
                bar::action(Action::new(
                    Icon::RotateCw,
                    s(ar, "Rotate", "تدوير"),
                    "R",
                    l,
                )),
                bar::action(Action::new(
                    Icon::FlipHorizontal,
                    s(ar, "Flip", "قلب"),
                    "",
                    l,
                )),
                bar::action(
                    Action::new(
                        Icon::Heart,
                        s(ar, "Favourite", "المفضلة"),
                        "Ctrl+D",
                        Some(()),
                    )
                    .on(on),
                ),
            ]),
            bar::segment(vec![
                bar::action(
                    Action::new(Icon::Info, s(ar, "Info", "المعلومات"), "I", Some(())).on(on),
                ),
                bar::action(
                    Action::new(Icon::Columns2, s(ar, "Compare", "مقارنة"), "", l).chosen(on),
                ),
            ]),
            bar::segment(vec![bar::action(Action::new(
                Icon::More,
                s(ar, "More", "المزيد"),
                "",
                Some(()),
            ))]),
        ])
    }
    fn photo() -> Element<'static, ()> {
        super::super::media::cover(mock::handle(Scene::Mountains, 1120, 168, 1))
    }
    let rows = vec![
        row("viewer", Act::Rest, |ar| viewer(ar, true, false)),
        row("hover", Act::Hover, |ar| viewer(ar, true, false)),
        row("tab focus", Act::Tab, |ar| viewer(ar, true, false)),
        row("on / chosen", Act::Rest, |ar| viewer(ar, true, true)),
        row("disabled", Act::Rest, |ar| viewer(ar, false, false)),
        row("over photo", Act::Rest, |ar| {
            iced::widget::stack![photo(), container(viewer(ar, true, false)).center(Fill)].into()
        }),
        row("top bar", Act::Rest, |ar| {
            iced::widget::stack![
                photo(),
                bar::top_bar(
                    vec![
                        bar::glass(Action::new(
                            Icon::Back.directed(),
                            s(ar, "Back", "رجوع"),
                            "Alt+←",
                            Some(()),
                        )),
                        bar::title(
                            s(ar, "IMG_2041.HEIC", "رحلة العقبة.jpg"),
                            Some((3, 128)),
                            240.0,
                        ),
                    ],
                    vec![bar::captions(
                        ["Minimise", "Maximise", "Close"],
                        [Some(()); 3]
                    )],
                ),
            ]
            .into()
        }),
        row("nav", Act::Rest, |ar| {
            iced::widget::stack![
                photo(),
                bar::sides(
                    Some(bar::nav(false, s(ar, "Previous", "السابقة"), "←", Some(()))),
                    Some(bar::nav(true, s(ar, "Next", "التالية"), "→", None)),
                ),
            ]
            .into()
        }),
        row("minimap", Act::Rest, |_| {
            let view = iced::Rectangle {
                x: 0.3,
                y: 0.55,
                width: 0.25,
                height: 0.3,
            };
            container(bar::minimap(
                mock::handle(Scene::CityNight, 300, 200, 5),
                1.5,
                96.0,
                view,
            ))
            .center(Fill)
            .into()
        }),
    ];
    sheet("floating_toolbar", Size::new(W, H), &rows);
}

/// The one floating widget over media (`chrome`): a bar of two groups parted by a divider, a
/// round button, a text bar, a panel and a menu, each over a bright photo (the goldens show the
/// flat fallback: the CPU renderer draws no glass), in the chrome's dark colours in both themes.
#[test]
fn chrome_sheet() {
    use super::super::chrome;
    use super::super::floating_toolbar::{self as bar, Action};
    use super::super::icon::Icon;
    use super::super::media::chrome_dark;
    use super::mock::{self, Scene};
    const W: f32 = 420.0;
    const H: f32 = 84.0;
    fn photo() -> Element<'static, ()> {
        super::super::media::cover(mock::handle(Scene::Mountains, 840, 168, 1))
    }
    fn over(content: impl FnOnce() -> Element<'static, ()>) -> Element<'static, ()> {
        iced::widget::stack![photo(), container(chrome_dark(content)).center(Fill)].into()
    }
    let rows = vec![
        row("bar", Act::Rest, |ar| {
            over(|| {
                chrome::bar(vec![
                    vec![
                        bar::bare(Action::new(Icon::ZoomOut, "", "", Some(()))),
                        bar::bare(Action::new(Icon::ZoomIn, "", "", Some(()))),
                    ],
                    vec![bar::action(Action::new(
                        Icon::RotateCw,
                        s(ar, "Rotate", "تدوير"),
                        "R",
                        Some(()),
                    ))],
                ])
            })
        }),
        row("bar hover", Act::Hover, |ar| {
            over(|| {
                chrome::bar(vec![vec![bar::action(Action::new(
                    Icon::Info,
                    s(ar, "Info", "المعلومات"),
                    "I",
                    Some(()),
                ))]])
            })
        }),
        row("round", Act::Rest, |_| {
            over(|| bar::glass(Action::new(Icon::Back.directed(), "", "", Some(()))))
        }),
        row("text bar", Act::Rest, |ar| {
            over(|| {
                bar::title(
                    s(ar, "IMG_2041.HEIC", "رحلة العقبة.jpg"),
                    Some((3, 128)),
                    200.0,
                )
            })
        }),
        row("panel", Act::Rest, |ar| {
            over(|| {
                chrome::panel(super::super::text::text(
                    Role::ROW_TITLE,
                    s(ar, "Resume from 0:12:41?", "متابعة من 0:12:41؟"),
                ))
            })
        }),
    ];
    sheet("chrome", Size::new(W, H), &rows);
}

/// The info panel's parts (`info_panel`): name and rating (filled stars), key / value sections,
/// tags, the histogram and its loading block, and the whole panel.
#[test]
fn info_panel_sheet() {
    use super::super::floating_toolbar::Action;
    use super::super::icon::Icon;
    use super::super::info_panel::{self as info, Histogram};
    use super::mock::{self, Scene};
    const W: f32 = 400.0;
    fn hist() -> Histogram {
        Histogram::of_rgba(&mock::rgba(Scene::Mountains, 160, 120, 1))
    }
    let rows = vec![
        row("name, rating", Act::Rest, |ar| {
            iced::widget::column![
                info::name(
                    s(ar, "IMG_2041.HEIC", "رحلة العقبة.jpg"),
                    Some(Action::new(Icon::Pencil, "Rename", "F2", Some(()))),
                ),
                info::rating(
                    4,
                    ["1", "2", "3", "4", "5"],
                    |_| Some(()),
                    Action::new(Icon::Heart, "Favourite", "Ctrl+D", Some(())).on(true),
                ),
            ]
            .spacing(6)
            .into()
        }),
        row("section", Act::Rest, |ar| {
            info::section(
                s(ar, "File", "الملف"),
                vec![
                    info::row(
                        s(ar, "Taken", "تاريخ الالتقاط"),
                        info::value(s(ar, "14 Jun 2025, 18:42", "14 يونيو 2025، 18:42"), false),
                    ),
                    info::row(
                        s(ar, "Size", "الحجم"),
                        info::value("4080 × 3072 · 3.1 MB", true),
                    ),
                    info::row(
                        s(ar, "Path", "المسار"),
                        info::path(
                            "D:/Photos/2025/Aqaba/IMG_2041.HEIC",
                            Action::new(Icon::Copy, "Copy path", "", Some(())),
                        ),
                    ),
                ],
            )
        }),
        row("tags", Act::Rest, |ar| {
            info::pills(vec![
                info::tag(
                    s(ar, "sunset", "غروب"),
                    Some(Action::new(Icon::Close, "Remove tag", "", Some(()))),
                ),
                info::tag(s(ar, "Aqaba 2025", "العقبة 2025"), None),
                info::add(s(ar, "Tag", "وسم"), "T", Some(())),
            ])
        }),
        row("tags hover", Act::Hover, |ar| {
            info::pills(vec![info::add(s(ar, "Tag", "وسم"), "T", Some(()))])
        }),
        row("histogram", Act::Rest, |_| info::histogram(Some(hist()))),
        row("loading", Act::Rest, |_| info::histogram(None)),
        row("panel", Act::Rest, |ar| {
            container(info::panel(
                s(ar, "Info", "المعلومات"),
                Action::new(Icon::Close, "Close", "Esc", Some(())),
                vec![info::histogram(Some(hist()))],
            ))
            .height(150)
            .into()
        }),
    ];
    sheet("info_panel", Size::new(W, 160.0), &rows);
}

/// The compare view (`compare_view`): 2-up with a differing value, 4-up with a focused pane and
/// the Best chip, and its toolbar.
#[test]
fn compare_view_sheet() {
    use super::super::compare_view::{self as cv, Layout, Pane};
    use super::super::media::Stage;
    use super::mock::{self, Scene};
    fn panes(n: usize, focused: Option<usize>, best: bool) -> Vec<Pane<'static>> {
        let data = [
            ('A', "IMG_1187.JPG", "4032 × 3024", "3.1 MB"),
            ('B', "IMG_1187 (1).JPG", "4032 × 3024", "2.9 MB"),
            ('C', "IMG_1188.JPG", "2016 × 1512", "0.9 MB"),
            ('D', "IMG_1189.JPG", "4032 × 3024", "3.1 MB"),
        ];
        (data.into_iter().take(n).enumerate())
            .map(|(i, (letter, name, dims, size))| Pane {
                image: mock::handle(Scene::Sunset, 400, 300, 9),
                letter,
                name,
                dimensions: dims,
                size,
                differs: (dims != data[0].2, size != data[0].3),
                focused: focused == Some(i),
                best: (best && i == 0).then_some("Best"),
                stage: Stage::Theme,
            })
            .collect()
    }
    let words = || cv::Words {
        two: "2-up",
        four: "4-up",
        sync: "Sync",
        zoom_out: "Zoom out",
        zoom: "Zoom",
        zoom_in: "Zoom in",
        swap: "Swap",
    };
    let sends = || cv::Sends {
        layout: [Some(()), Some(())],
        sync: Some(()),
        zoom_out: Some(()),
        zoom: Some(()),
        zoom_in: Some(()),
        swap: Some(()),
    };
    let rows = vec![
        row("2-up", Act::Rest, |_| {
            container(cv::panes(Layout::Two, 0.0, panes(2, None, false)))
                .height(Fill)
                .into()
        }),
        row("4-up focus", Act::Rest, |_| {
            cv::panes(Layout::Four, 0.0, panes(4, Some(2), true))
        }),
        row("toolbar", Act::Rest, move |_| {
            container(cv::toolbar(
                Layout::Two,
                true,
                "16%".into(),
                words(),
                sends(),
                None,
            ))
            .center(Fill)
            .into()
        }),
    ];
    sheet("compare_view", Size::new(760.0, 260.0), &rows);
}

/// The empty state (`empty_state`): first run with its CTA, a quiet second action and the
/// shortcut, a zero-results state, the hovered CTA, and the small variant.
#[test]
fn empty_state_sheet() {
    use super::super::empty_state::{self as empty, EmptyState};
    use super::super::icon::Icon;
    let first = |ar: bool| {
        empty::empty_state(EmptyState {
            glyph: Icon::FolderPlus,
            headline: s(ar, "Add your first folder", "أضف مجلدك الأول"),
            body: s(
                ar,
                "Lucidra reads the folders you already have. Nothing is copied or uploaded.",
                "يقرأ Lucidra المجلدات الموجودة لديك. لا يُنسخ أو يُرفع أي شيء.",
            ),
            primary: Some((s(ar, "Add folder", "إضافة مجلد"), ())),
            secondary: Some((s(ar, "Learn how", "اعرف كيف"), ())),
            keys: &["Ctrl", "O"],
        })
    };
    let rows = vec![
        row("first run", Act::Rest, first),
        row("tab focus", Act::Tab, first),
        row("zero results", Act::Rest, |ar| {
            empty::empty_state(EmptyState {
                glyph: Icon::Search,
                headline: s(ar, "No results", "لا نتائج"),
                body: s(
                    ar,
                    "Nothing matches type:video ratio:>3.4.",
                    "لا شيء يطابق type:video ratio:>3.4.",
                ),
                primary: Some((s(ar, "Clear filters", "مسح عوامل التصفية"), ())),
                secondary: None,
                keys: &["Esc"],
            })
        }),
        row("small", Act::Rest, |ar| {
            empty::small(
                Icon::Tag,
                s(ar, "No tags yet", "لا وسوم بعد"),
                Some((s(ar, "Add tag", "إضافة وسم"), ())),
            )
        }),
    ];
    sheet("empty_state", Size::new(480.0, 300.0), &rows);
}

/// Lucidra: the scrubber's rows (`scrubber`): rest, handle, dragged, focused, A-B, loading,
/// and the thin bar; never mirrored (the Arabic column's rail runs left to right too).
#[test]
fn scrubber_sheet() {
    use super::super::scrubber::Scrubber;
    const CHAPTERS: [f32; 5] = [412.0, 1530.0, 2467.0, 4105.0, 5820.0];
    fn film() -> Scrubber<'static, ()> {
        Scrubber::new(6482.0, 761.0)
            .buffered(1200.0)
            .chapters(CHAPTERS)
            .on_seek(|_| ())
    }
    let rows = vec![
        row("rest", Act::Rest, |_| film().full()),
        row("handle", Act::Rest, |_| film().handle(true).full()),
        row("dragged", Act::Rest, |_| film().dragging(true).full()),
        row("focused", Act::Rest, |_| film().focused(true).full()),
        row("a-b loop", Act::Rest, |_| {
            film().ab(600.0, 690.0).handle(true).full()
        }),
        row("remaining", Act::Rest, |_| film().remaining(true).full()),
        row("loading", Act::Rest, |_| {
            Scrubber::<()>::new(0.0, 0.0).full()
        }),
        row("song", Act::Rest, |_| {
            Scrubber::<()>::new(198.0, 72.0).full()
        }),
        row("thin", Act::Rest, |_| film().thin()),
    ];
    sheet("scrubber", Size::new(420.0, 40.0), &rows);
}

/// The scrubber's hover preview: thumbnail, chapter, timecode; without a cached thumbnail the
/// timecode alone; at the rail's start the card stays inside.
#[test]
fn scrubber_preview_sheet() {
    use super::super::scrubber::{Hover, Scrubber};
    use super::mock::{self, Scene};
    let hover = |ar: bool, at: f32, thumb: bool| Hover {
        at,
        chapter: Some(match at < 412.0 {
            true => s(ar, "Cold open", "البداية").to_string(),
            false => s(ar, "The storm", "العاصفة").to_string(),
        }),
        thumb: thumb.then(|| (mock::handle(Scene::Beach, 320, 180, 31), 16.0 / 9.0)),
    };
    let film = |h: Hover| -> Element<'static, ()> {
        let bar = Scrubber::new(6482.0, 761.0)
            .buffered(1200.0)
            .chapters([412.0, 1530.0, 2467.0, 4105.0, 5820.0])
            .handle(true)
            .hover(h)
            .full();
        container(bar).align_bottom(Fill).padding([10, 0]).into()
    };
    let rows = vec![
        row("thumbnail", Act::Rest, move |ar| {
            film(hover(ar, 2467.0, true))
        }),
        row("time only", Act::Rest, move |ar| {
            film(hover(ar, 4400.0, false))
        }),
        row("at the start", Act::Rest, move |ar| {
            film(hover(ar, 120.0, true))
        }),
    ];
    sheet("scrubber_preview", Size::new(420.0, 210.0), &rows);
}

/// The mini player over video (`mini_player::video`): hovered, at rest, paused, dragged.
#[test]
fn mini_player_sheet() {
    use super::super::mini_player::{Video, Words, video};
    use super::super::scrubber::Scrubber;
    use super::mock::{self, Scene};
    let pip = |chrome: bool, playing: bool, held: bool| {
        move |_ar| -> Element<'static, ()> {
            let v = Video {
                frame: mock::handle(Scene::Beach, 640, 360, 11),
                chrome,
                playing,
                held,
                progress: Scrubber::new(6482.0, 761.0).chapters([412.0, 1530.0]),
                siblings: (true, false),
                words: Words::EN,
            };
            container(video(v, |_| ())).width(320).height(180).into()
        }
    };
    let rows = vec![
        row("hover", Act::Rest, pip(true, true, false)),
        row("rest", Act::Rest, pip(false, true, false)),
        row("paused", Act::Rest, pip(false, false, false)),
        row("held", Act::Rest, pip(false, true, true)),
    ];
    sheet("mini_player", Size::new(352.0, 200.0), &rows);
}

/// The audio mini player (`mini_player::audio`): playing, paused at the queue's end, no art.
#[test]
fn mini_player_audio_sheet() {
    use super::super::mini_player::{Audio, Words, audio};
    use super::mock::{self, Scene};
    let body = |playing: bool, art: bool, last: bool| {
        move |ar: bool| -> Element<'static, ()> {
            let a = Audio {
                art: art.then(|| mock::handle(Scene::Abstract, 128, 128, 21)),
                title: s(ar, "Glass Harbour", "سهر الليالي"),
                byline: s(ar, "Nadia Haddad · Coastlines", "فرقة الطريق · مدن"),
                position: 72.0,
                duration: 198.0,
                playing,
                siblings: (true, !last),
                held: false,
                words: Words::EN,
                on_seek: None,
            };
            container(audio(a, |_| ())).width(360).height(88).into()
        }
    };
    let rows = vec![
        row("playing", Act::Rest, body(true, true, false)),
        row("paused, last", Act::Rest, body(false, true, true)),
        row("no art", Act::Rest, body(true, false, false)),
    ];
    sheet("mini_player_audio", Size::new(392.0, 104.0), &rows);
}

/// The floating player (`float_player`): the pill playing and paused, no art, the video card.
#[test]
fn float_player_sheet() {
    use super::super::float_player::{FloatPlayer, Size as Look, Words, float_player};
    use super::mock::{self, Scene};
    let words = Words {
        previous: "Previous",
        play: "Play",
        pause: "Pause",
        next: "Next",
        expand: "Open player",
        stop: "Stop",
    };
    let body = move |look: Look, playing: bool, art: bool, width: f32, hover: bool| {
        move |ar: bool| -> Element<'static, ()> {
            let p = FloatPlayer {
                size: look,
                art: (art && look == Look::Pill).then(|| mock::handle(Scene::Abstract, 80, 80, 21)),
                picture: (look == Look::Card).then(|| {
                    iced::widget::image(mock::handle(Scene::Sunset, 816, 460, 11))
                        .width(Fill)
                        .height(Fill)
                        .content_fit(iced::ContentFit::Cover)
                        .into()
                }),
                title: s(ar, "Glass Harbour", "سهر الليالي"),
                byline: s(ar, "Nadia Saleh", "فرقة الطريق"),
                playing,
                siblings: (true, true),
                scrub: {
                    // (hovered: the line grown, its handle and the timecode over it, 1:35 of 3:40)
                    let s = super::super::scrubber::Scrubber::new(220.0, 99.0);
                    match hover {
                        true => s.hover(super::super::scrubber::Hover {
                            at: 95.0,
                            chapter: None,
                            thumb: None,
                        }),
                        false => s,
                    }
                },
                words,
                width,
                picture_h: super::super::float_player::picture_height(width),
                close: 0.0,
            };
            float_player(p, |_| ())
        }
    };
    let rows = vec![
        row(
            "pill",
            Act::Rest,
            body(Look::Pill, true, true, 420.0, false),
        ),
        row(
            "paused, no art",
            Act::Rest,
            body(Look::Pill, false, false, 420.0, false),
        ),
        row(
            "narrow 360",
            Act::Rest,
            body(Look::Pill, true, true, 360.0, false),
        ),
        row(
            "narrow 280",
            Act::Rest,
            body(Look::Pill, true, true, 280.0, false),
        ),
        row(
            "narrow 200",
            Act::Rest,
            body(Look::Pill, true, true, 200.0, false),
        ),
        row(
            "narrow 110",
            Act::Rest,
            body(Look::Pill, true, true, 110.0, false),
        ),
        row(
            "video card",
            Act::Rest,
            body(Look::Card, true, false, 420.0, false),
        ),
        row(
            "pill, line hovered",
            Act::Rest,
            body(Look::Pill, true, true, 420.0, true),
        ),
        row(
            "card, line hovered",
            Act::Rest,
            body(Look::Card, true, false, 420.0, true),
        ),
    ];
    sheet("float_player", Size::new(452.0, 316.0), &rows);
}

/// Now playing's queue rows (`now_playing::queue`) and its stage card.
#[test]
fn now_playing_sheet() {
    use super::super::now_playing::{Queue, Row, Words, queue};
    use super::mock::{self, Scene};
    let list = |current: usize, focused: Option<usize>| {
        move |ar: bool| -> Element<'static, ()> {
            let rows = vec![
                Row {
                    art: Some(mock::handle(Scene::Abstract, 80, 80, 21)),
                    title: "Low Tide",
                    artist: "Nadia Haddad",
                    seconds: 214,
                    failed: false,
                },
                Row {
                    art: None,
                    title: "سهر الليالي",
                    artist: "فرقة الطريق",
                    seconds: 247,
                    failed: false,
                },
                Row {
                    art: Some(mock::handle(Scene::Abstract, 80, 80, 24)),
                    title: "Night Market",
                    artist: "The Northern Line",
                    seconds: 263,
                    failed: false,
                },
            ];
            let q = Queue {
                rows,
                start: 0,
                total: 0,
                current,
                focused,
                summary: s(ar, "3 songs · 12 min", "3 أغاني · 12 دقيقة").into(),
                words: Words::EN,
            };
            container(queue(q, |_| ())).height(300).into()
        }
    };
    let rows = vec![
        row("current 1", Act::Rest, list(0, None)),
        row("focus 3", Act::Rest, list(1, Some(2))),
    ];
    sheet("now_playing", Size::new(360.0, 300.0), &rows);
}

/// The now-playing bar docked under a page (`now_playing::dock`), and a queue row that could
/// not be played (`failed`: the `alert` glyph).
#[test]
fn now_playing_dock_sheet() {
    use super::super::now_playing::{Dock, DockWords, Queue, Repeat, Row, Words, dock, queue};
    use super::super::scrubber::Scrubber;
    use super::mock::{self, Scene};
    let bar = |art: bool, playing: bool| {
        move |ar: bool| -> Element<'static, ()> {
            let d = Dock {
                art: art.then(|| mock::handle(Scene::Abstract, 96, 96, 21)),
                title: s(ar, "Salt Roads", "سهر الليالي"),
                byline: s(ar, "Nour Khalil · Desert Glass", "فرقة الطريق · مدن"),
                progress: Scrubber::new(258.0, 102.0),
                position: 102.0,
                duration: 258.0,
                playing,
                shuffle: !playing,
                repeat: if playing { Repeat::Off } else { Repeat::One },
                previous: playing,
                volume: 70,
                words: Words::EN,
                dock_words: DockWords::EN,
            };
            container(dock(d, |_| ())).center_y(Fill).into()
        }
    };
    let failed = |ar: bool| -> Element<'static, ()> {
        let rows = vec![
            Row {
                art: None,
                title: s(ar, "Broken file", "ملف تالف"),
                artist: s(ar, "Unknown artist", "فنان غير معروف"),
                seconds: 0,
                failed: true,
            },
            Row {
                art: Some(mock::handle(Scene::Abstract, 80, 80, 24)),
                title: "Night Market",
                artist: "The Northern Line",
                seconds: 263,
                failed: false,
            },
        ];
        let q = Queue {
            rows,
            start: 0,
            total: 0,
            current: 1,
            focused: None,
            summary: s(ar, "2 songs · 4 min", "أغنيتان · 4 دقائق").into(),
            words: Words::EN,
        };
        container(queue(q, |_| ())).height(170).into()
    };
    let rows = vec![
        row("playing", Act::Rest, bar(true, true)),
        row("paused, no art", Act::Rest, bar(false, false)),
        row("failed row", Act::Rest, failed),
    ];
    sheet("now_playing_dock", Size::new(1000.0, 170.0), &rows);
}

/// Waveform levels for the gallery: a smooth, music-like curve.
static WAVE: [u8; 84] = {
    let mut v = [0u8; 84];
    let mut i = 0;
    while i < 84 {
        // (a triangle-ish envelope with a ripple; const-evaluable)
        let base = if i < 42 { i * 4 } else { (84 - i) * 4 };
        let ripple = (i * 37) % 60;
        let x = base + ripple;
        v[i] = if x > 255 { 255 } else { x as u8 };
        i += 1;
    }
    v
};

/// Now playing's stage card (`now_playing::stage`): art, title, progress, transport.
#[test]
fn now_playing_stage_sheet() {
    use super::super::now_playing::{Repeat, Stage, Words, stage, stage_card};
    use super::super::scrubber::Scrubber;
    use super::mock::{self, Scene};
    let view = |art: bool| {
        move |ar: bool| -> Element<'static, ()> {
            let st = Stage {
                art: art.then(|| mock::handle(Scene::Abstract, 400, 400, 21)),
                art_px: 200.0,
                title: s(ar, "Glass Harbour", "سهر الليالي"),
                artist: s(ar, "Nadia Haddad", "فرقة الطريق"),
                album: s(ar, "Coastlines", "مدن"),
                year: None,
                progress: if art {
                    crate::waveform::Waveform::new(Some(&WAVE), 198.0, 72.0).view()
                } else {
                    Scrubber::new(198.0, 72.0).stacked()
                },
                details: vec![
                    crate::waveform::Detail::Text("FLAC 24-bit".into()),
                    crate::waveform::Detail::Text("96 kHz".into()),
                    crate::waveform::Detail::On("Gapless".into()),
                    crate::waveform::Detail::Text("ReplayGain album −6.2 dB".into()),
                ],
                playing: true,
                shuffle: true,
                repeat: Repeat::One,
                favourite: false,
                volume: 30,
                previous: false,
                words: Words::EN,
            };
            stage_card(stage(st, |_| ()), st_tint(art))
        }
    };
    fn st_tint(art: bool) -> Option<iced::Color> {
        art.then(|| iced::Color::from_rgb(0.8, 0.5, 0.7))
    }
    let rows = vec![
        row("art", Act::Rest, view(true)),
        row("no art", Act::Rest, view(false)),
    ];
    sheet("now_playing_stage", Size::new(560.0, 520.0), &rows);
}

/// Lucidra: the library sidebar G2 (`design/canvas/Sidebar-Approved-G2.dc.html`, as the board
/// draws it: all four groups, the later pages included): every group open, Collections folded, and
/// each as the icon rail; Latin and Arabic (mirrored). The board's rows at 1x are the same y.
#[test]
fn sidebar_sheet() {
    use super::super::icon::Icon;
    use super::super::sidebar::{self, Group, Item, Sidebar};
    fn item(
        icon: Icon,
        label: &'static str,
        count: Option<&'static str>,
        active: bool,
    ) -> Item<'static, ()> {
        Item {
            icon,
            label,
            count,
            active,
            lit: None,
            on_press: (),
            id: None,
            on_menu: None,
        }
    }
    fn data(ar: bool, collapsed: bool, collections_open: bool) -> Sidebar<'static, ()> {
        let g = |label, open, items| Group {
            label,
            open,
            on_toggle: (),
            items,
        };
        Sidebar {
            groups: vec![
                g(
                    s(ar, "Your media", "وسائطك"),
                    true,
                    vec![
                        item(
                            Icon::Picture,
                            s(ar, "Timeline", "الخط الزمني"),
                            Some("2,341"),
                            true,
                        ),
                        item(Icon::Music, s(ar, "Music", "الموسيقى"), Some("230"), false),
                        item(Icon::Film, s(ar, "Videos", "الفيديو"), Some("169"), false),
                    ],
                ),
                g(
                    s(ar, "Collections", "المجموعات"),
                    collections_open,
                    vec![
                        item(Icon::Heart, s(ar, "Favorites", "المفضلة"), Some("0"), false),
                        item(Icon::Album, s(ar, "Albums", "الألبومات"), None, false),
                        item(Icon::Folder, s(ar, "Folders", "المجلدات"), Some("3"), false),
                    ],
                ),
                g(
                    s(ar, "Smart albums", "الألبومات الذكية"),
                    true,
                    vec![
                        item(Icon::Sparkles, s(ar, "Ultrawide", "عريضة جدًا"), None, false),
                        item(
                            Icon::Sparkles,
                            s(ar, "4K and above", "4K وأعلى"),
                            None,
                            false,
                        ),
                        item(Icon::Plus, s(ar, "Smart album", "ألبوم ذكي"), None, false),
                    ],
                ),
                g(
                    s(ar, "Tidy up", "ترتيب"),
                    true,
                    vec![
                        item(Icon::Copy, s(ar, "Duplicates", "المكررات"), None, false),
                        item(
                            Icon::Wallpaper,
                            s(ar, "Wallpapers", "الخلفيات"),
                            None,
                            false,
                        ),
                        item(Icon::HardDrive, s(ar, "Storage", "التخزين"), None, false),
                    ],
                ),
            ],
            trash: item(Icon::Trash, s(ar, "Trash", "المهملات"), None, false),
            settings: item(Icon::Settings, s(ar, "Settings", "الإعدادات"), None, false),
            meter: None,
            collapsed,
            toggle_label: match collapsed {
                false => s(ar, "Collapse", "طي"),
                true => s(ar, "Expand", "توسيع"),
            },
            toggle_keys: "Ctrl+B",
            on_toggle: (),
        }
    }
    let rows = vec![
        row("all open", Act::Rest, |ar| {
            sidebar::sidebar(data(ar, false, true))
        }),
        row("Collections folded", Act::Rest, |ar| {
            sidebar::sidebar(data(ar, false, false))
        }),
        row("rail, all open", Act::Rest, |ar| {
            sidebar::sidebar(data(ar, true, true))
        }),
        row("rail, folded", Act::Rest, |ar| {
            sidebar::sidebar(data(ar, true, false))
        }),
    ];
    sheet("sidebar", Size::new(300.0, 760.0), &rows);
}

/// `context_menu`: a row at rest, under the pointer, the keyboard's, a toggle that is on, a
/// dimmed one, a submenu row; and a separator (Lucidra, flow 7).
#[test]
fn context_menu_sheet() {
    use super::super::context_menu::{Row as MenuRow, row as menu_row, separator};
    use super::super::icon::Icon;
    let r =
        |icon, label: (&'static str, &'static str), hint, submenu, checked, focused, live: bool| {
            move |ar| {
                let _dir = super::super::dir::scope(ar);
                let label = s(ar, label.0, label.1);
                container(menu_row(MenuRow {
                    icon,
                    label,
                    hint,
                    submenu,
                    checked,
                    focused,
                    on_press: live.then_some(()),
                    on_enter: None,
                }))
                .width(240.0)
                .into()
            }
        };
    let show = ("Show in folder", "إظهار في المجلد");
    let rows = vec![
        row(
            "row",
            Act::Rest,
            r(Icon::FolderOpen, show, None, false, false, false, true),
        ),
        row(
            "row hover",
            Act::Hover,
            r(Icon::FolderOpen, show, None, false, false, false, true),
        ),
        row(
            "row keyboard",
            Act::Rest,
            r(
                Icon::ArrowUpRight,
                ("Open", "فتح"),
                Some("Enter"),
                false,
                false,
                true,
                true,
            ),
        ),
        row(
            "row checked",
            Act::Rest,
            r(
                Icon::Fullscreen,
                ("Full screen", "ملء الشاشة"),
                Some("F"),
                false,
                true,
                false,
                true,
            ),
        ),
        row(
            "row dimmed",
            Act::Rest,
            r(
                Icon::Scan,
                ("Fit to window", "ملاءمة النافذة"),
                Some("0"),
                false,
                false,
                false,
                false,
            ),
        ),
        row(
            "submenu",
            Act::Rest,
            r(
                Icon::Gauge,
                ("Speed", "السرعة"),
                None,
                true,
                false,
                false,
                true,
            ),
        ),
        row("separator", Act::Rest, |_| {
            container(separator::<()>()).width(240.0).into()
        }),
    ];
    sheet("context_menu", Size::new(264.0, 44.0), &rows);
}
