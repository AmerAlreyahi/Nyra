// SPDX-License-Identifier: GPL-3.0-or-later
//! Viewer states (`docs/design/screens.md`, Review PR 1): toolbar, zen, portrait-dark, info,
//! info-docked, zoom-100, transparent, error, loading, compare-2up, compare-4up, plus the empty
//! window, the Undo toast after a trash and an ultrawide photo.
//!
//! Every state is the same window: the photo on the stage, fitted (letterboxed, never cropped),
//! and the floating chrome over it (`floating_toolbar`): the top bar (back, the title pill, the
//! caption buttons), the previous / next edge buttons and the toolbar, with both scrims.
use iced::widget::{Space, column, container, stack};
use iced::{Element, Fill, Length, Padding, Rectangle, Size};
use lucidra_kit::compare_view::{self, Layout, Pane};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::error_card::{self, ErrorCard};
use lucidra_kit::floating_toolbar::{self as bar, Action};
use lucidra_kit::icon::Icon;
use lucidra_kit::info_panel::{self as info, Histogram};
use lucidra_kit::media::{self, Stage};
use lucidra_kit::option_list;
use lucidra_kit::testing::mock::Scene;
use lucidra_kit::tokens::{settings, viewer as v, widget_e};
use lucidra_kit::{chip, dir, toast};

use crate::mock::{self, M1, M1_FILE, M1_FILE_AR, M2_INDEX, M3, M5, M7_FILE, M8, photo_aspect, t};
use crate::{REVIEW, Screen, WIDE};

/// This group's screens, in review order.
pub fn screens() -> Vec<Screen> {
    vec![
        Screen::new("viewer", "toolbar", REVIEW, toolbar),
        Screen::new("viewer", "toolbar-wide", WIDE, toolbar_wide),
        Screen::new("viewer", "zen", REVIEW, zen),
        Screen::new("viewer", "portrait-dark", REVIEW, portrait_dark),
        Screen::new("viewer", "info", REVIEW, info_open),
        Screen::new("viewer", "info-docked", REVIEW, info_docked),
        Screen::new("viewer", "zoom-100", REVIEW, zoom_100),
        Screen::new("viewer", "transparent", REVIEW, transparent),
        Screen::new("viewer", "error", REVIEW, error),
        Screen::new("viewer", "loading", REVIEW, loading),
        Screen::new("viewer", "ultrawide", REVIEW, ultrawide),
        Screen::new("viewer", "trash-undo", REVIEW, trash_undo),
        Screen::new("viewer", "empty", REVIEW, empty),
        Screen::new("viewer", "compare-2up", REVIEW, compare_2up),
        Screen::new("viewer", "compare-2up-wide", WIDE, compare_2up),
        Screen::new("viewer", "compare-4up", REVIEW, compare_4up),
    ]
}

// --- mock photos ---

/// M1: 4080 × 3072 (Pixel 8 Pro), the landscape with the high-key sky.
const M1_ASPECT: f32 = 4080.0 / 3072.0;
/// M3: a 3:4 portrait.
const M3_ASPECT: f32 = 3.0 / 4.0;
/// The long side photos are generated at (logical px; painted at 2x).
const LONG: f32 = 1920.0;

fn m1() -> iced::widget::image::Handle {
    photo_aspect(M1.0, M1.1, M1_ASPECT, LONG)
}

/// The fit zoom of a `w × h` image in the window (spec: the readout shows it).
fn fit_percent(w: f32, h: f32, room: Size) -> String {
    let z = (room.width / w).min(room.height / h) * 100.0;
    format!("{}%", z.round())
}

/// The part `view` (0..1) of `scene` painted whole at `full` px: a 100 % zoom shows real
/// pixels, not an upscaled thumbnail (made once: every variant shares it).
fn crop(scene: (Scene, u64), full: (u32, u32), view: Rectangle) -> iced::widget::image::Handle {
    use std::sync::OnceLock;
    static MADE: OnceLock<iced::widget::image::Handle> = OnceLock::new();
    MADE.get_or_init(|| {
        let (w, h) = full;
        let px = lucidra_kit::testing::mock::rgba(scene.0, w, h, scene.1);
        let (x0, y0) = ((view.x * w as f32) as u32, (view.y * h as f32) as u32);
        let (cw, ch) = (
            (view.width * w as f32) as u32,
            (view.height * h as f32) as u32,
        );
        let mut out = Vec::with_capacity((cw * ch * 4) as usize);
        for y in y0..y0 + ch {
            let at = ((y * w + x0) * 4) as usize;
            out.extend_from_slice(&px[at..at + (cw * 4) as usize]);
        }
        iced::widget::image::Handle::from_rgba(cw, ch, out)
    })
    .clone()
}

/// M6: a transparent PNG (a lens mark with a soft glow) `px` square: opaque, half-transparent
/// and clear pixels, so the checker shows through.
fn transparent_mark(px: u32) -> iced::widget::image::Handle {
    let n = px as f32;
    let mut out = Vec::with_capacity((px * px * 4) as usize);
    let smooth = |e0: f32, e1: f32, x: f32| ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    for y in 0..px {
        for x in 0..px {
            let (u, v) = ((x as f32 + 0.5) / n - 0.5, (y as f32 + 0.5) / n - 0.5);
            let r = (u * u + v * v).sqrt();
            let aa = 1.0 / n;
            // the ring 0.30..0.40, the lens disc < 0.22, a glow fading out to 0.48
            let ring = smooth(0.30 - aa, 0.30 + aa, r) * (1.0 - smooth(0.40 - aa, 0.40 + aa, r));
            let disc = 1.0 - smooth(0.22 - aa, 0.22 + aa, r);
            let glow = (1.0 - smooth(0.40, 0.48, r)) * smooth(0.22, 0.30, r) * 0.35;
            // violet → blue across, a white highlight up-left in the disc
            let t = (u + v + 1.0) / 2.0;
            let base = [0.42 + 0.10 * t, 0.25 + 0.20 * t, 0.88 - 0.10 * t];
            let hi =
                (1.0 - smooth(0.0, 0.09, ((u + 0.08).powi(2) + (v + 0.08).powi(2)).sqrt())) * disc;
            let a = ring.max(disc * 0.92).max(glow);
            let mix = |c: f32| (c * (1.0 - hi) + hi).clamp(0.0, 1.0);
            out.extend_from_slice(&[
                (mix(base[0]) * 255.0) as u8,
                (mix(base[1]) * 255.0) as u8,
                (mix(base[2]) * 255.0) as u8,
                (a * 255.0).round() as u8,
            ]);
        }
    }
    iced::widget::image::Handle::from_rgba(px, px, out)
}

// --- chrome ---

/// What the Viewer toolbar shows.
struct Bar {
    zoom: String,
    /// The image is decoded (zoom and edits work).
    live: bool,
    favourite: bool,
    info_open: bool,
}

impl Bar {
    fn fitted(zoom: String) -> Bar {
        Bar {
            zoom,
            live: true,
            favourite: false,
            info_open: false,
        }
    }
}

/// The Viewer toolbar: [− zoom +] [rotate flip ♡] [info compare slideshow] [trash more].
fn viewer_bar(b: &Bar) -> Element<'static, ()> {
    let live = b.live.then_some(());
    bar::tray(vec![
        bar::segment(vec![
            bar::action(Action::new(
                Icon::ZoomOut,
                t("Zoom out", "تصغير"),
                "−",
                live,
            )),
            bar::readout(b.zoom.clone(), t("Zoom", "التكبير"), live),
            bar::action(Action::new(Icon::ZoomIn, t("Zoom in", "تكبير"), "+", live)),
        ]),
        bar::segment(vec![
            bar::action(Action::new(Icon::RotateCw, t("Rotate", "تدوير"), "R", live)),
            bar::action(Action::new(
                Icon::FlipHorizontal,
                t("Flip", "قلب"),
                "",
                live,
            )),
            bar::action(
                Action::new(Icon::Heart, t("Favourite", "المفضلة"), "Ctrl+D", Some(()))
                    .on(b.favourite),
            ),
        ]),
        bar::segment(vec![
            bar::action(
                Action::new(Icon::Info, t("Info", "المعلومات"), "I", Some(())).on(b.info_open),
            ),
            bar::action(Action::new(
                Icon::Columns2,
                t("Compare", "مقارنة"),
                "",
                live,
            )),
            bar::action(Action::new(
                Icon::Presentation,
                t("Slideshow", "عرض الشرائح"),
                "Space",
                Some(()),
            )),
        ]),
        bar::segment(vec![
            bar::action(Action::new(
                Icon::Trash,
                t("Move to trash", "نقل إلى سلة المهملات"),
                "Del",
                Some(()),
            )),
            bar::action(Action::new(Icon::More, t("More", "المزيد"), "", Some(()))),
        ]),
    ])
}

/// The top bar: back and the title pill at the start, the caption buttons at the end.
fn top(name: &str, position: Option<(usize, usize)>) -> Element<'static, ()> {
    let mut start = vec![bar::glass(Action::new(
        Icon::Back.directed(),
        t("Back to library", "العودة إلى المكتبة"),
        "Alt+←",
        Some(()),
    ))];
    if !name.is_empty() {
        start.push(bar::title(name, position, 420.0));
    }
    bar::top_bar(start, vec![captions()])
}

fn captions() -> Element<'static, ()> {
    bar::captions(
        [
            t("Minimise", "تصغير النافذة"),
            t("Maximise", "تكبير النافذة"),
            t("Close", "إغلاق"),
        ],
        [Some(()), Some(()), Some(())],
    )
}

/// The previous / next edge buttons (keys as seen: in RTL → is previous).
fn sides() -> Element<'static, ()> {
    bar::sides(
        Some(bar::nav(
            false,
            t("Previous", "السابقة"),
            t("←", "→"),
            Some(()),
        )),
        Some(bar::nav(true, t("Next", "التالية"), t("→", "←"), Some(()))),
    )
}

/// The file name in this direction's mock (an Arabic name in RTL renders: bidi both ways).
fn m1_name() -> &'static str {
    t(M1_FILE, M1_FILE_AR)
}

/// `stage` (the photo, its scrims on: `fitted`) with all the chrome: the top bar, the edge
/// buttons, `toolbar`.
fn chrome(
    stage: Element<'static, ()>,
    title: (&str, Option<(usize, usize)>),
    toolbar: Element<'static, ()>,
    nav: bool,
) -> Element<'static, ()> {
    let mut layers = stack![stage].width(Fill).height(Fill);
    if nav {
        layers = layers.push(sides());
    }
    layers
        .push(container(top(title.0, title.1)).align_top(Fill))
        .push(bar::bottom(toolbar))
        .into()
}

/// A photo of `image` px fitted on the Viewer's stage in a `room` window, with the scrims over
/// it (chrome shown) or not (zen).
fn fitted(
    stage: Stage,
    handle: iced::widget::image::Handle,
    image: Size,
    room: Size,
    scrims: bool,
) -> Element<'static, ()> {
    bar::fitted(stage, handle, image, room, scrims)
}

const M1_PX: Size = Size::new(4080.0, 3072.0);

// --- states ---

/// viewer/toolbar ◆: M1 with all chrome shown.
fn toolbar() -> Element<'static, ()> {
    toolbar_in(REVIEW)
}

fn toolbar_wide() -> Element<'static, ()> {
    toolbar_in(WIDE)
}

fn toolbar_in(room: Size) -> Element<'static, ()> {
    let mut b = Bar::fitted(fit_percent(M1_PX.width, M1_PX.height, room));
    b.favourite = true;
    chrome(
        fitted(Stage::Theme, m1(), M1_PX, room, true),
        (m1_name(), Some(M2_INDEX)),
        viewer_bar(&b),
        true,
    )
}

/// viewer/zen: the same photo, no chrome at all.
fn zen() -> Element<'static, ()> {
    fitted(Stage::Theme, m1(), M1_PX, REVIEW, false)
}

/// viewer/portrait-dark: a low-key portrait letterboxed on the stage.
fn portrait_dark() -> Element<'static, ()> {
    chrome(
        fitted(
            Stage::Theme,
            photo_aspect(M3.0, M3.1, M3_ASPECT, LONG),
            Size::new(3024.0, 4032.0),
            REVIEW,
            true,
        ),
        (mock::FILES[3], Some((4, 128))),
        viewer_bar(&Bar::fitted(fit_percent(3024.0, 4032.0, REVIEW))),
        true,
    )
}

/// The info panel for M1 (M4's EXIF), `docked` or over the media.
fn panel(docked: bool) -> Element<'static, ()> {
    let exif = |i: usize| mock::M4_EXIF[i];
    let key = |i: usize| t(exif(i).0, exif(i).1);
    let val = |i: usize, mono: bool| info::value(exif(i).2, mono);
    let hist = {
        let px = lucidra_kit::testing::mock::rgba(M1.0, 408, 307, M1.1);
        Histogram::of_rgba(&px)
    };
    let taken = t(exif(7).2, mock::M4_TAKEN_AR);
    let body = vec![
        column![
            info::name(
                m1_name(),
                Some(Action::new(
                    Icon::Pencil,
                    t("Rename", "إعادة التسمية"),
                    "F2",
                    Some(())
                )),
            ),
            info::rating(
                4,
                [
                    t("1 star", "نجمة واحدة"),
                    t("2 stars", "نجمتان"),
                    t("3 stars", "3 نجوم"),
                    t("4 stars", "4 نجوم"),
                    t("5 stars", "5 نجوم"),
                ],
                |_| Some(()),
                Action::new(Icon::Heart, t("Favourite", "المفضلة"), "Ctrl+D", Some(()),).on(true),
            ),
        ]
        .spacing(6)
        .into(),
        info::histogram(Some(hist)),
        info::section(
            t("File", "الملف"),
            vec![
                info::row(t("Taken", "تاريخ الالتقاط"), info::value(taken, false)),
                info::row(
                    t("Size", "الحجم"),
                    info::value("4080 × 3072 · 3.1 MB", true),
                ),
                info::row(
                    key(9),
                    info::path(
                        exif(9).2,
                        Action::new(Icon::Copy, t("Copy path", "نسخ المسار"), "", Some(())),
                    ),
                ),
            ],
        ),
        info::section(
            t("Camera", "الكاميرا"),
            vec![
                info::row(key(0), info::value(exif(0).2, false)),
                info::row(
                    t("Exposure", "التعريض"),
                    info::value("f/1.7 · 1/120 s · ISO 64", true),
                ),
            ],
        ),
        info::section(
            t("Location", "الموقع"),
            vec![
                info::row(
                    t("Place", "المكان"),
                    info::value(t(mock::M4_PLACE.0, mock::M4_PLACE.1), false),
                ),
                info::row(t("Coordinates", "الإحداثيات"), val(8, true)),
                container(chip::link(
                    Icon::MapPin,
                    t("Open in map", "فتح في الخريطة"),
                    (),
                ))
                .padding(Padding::ZERO.top(4))
                .width(Fill)
                .align_x(dir::start())
                .into(),
            ],
        ),
        info::section(
            t("Tags", "الوسوم"),
            vec![info::pills(vec![
                info::tag(
                    t(mock::M4_TAGS[0].0, mock::M4_TAGS[0].1),
                    Some(Action::new(
                        Icon::Close,
                        t("Remove tag", "إزالة الوسم"),
                        "",
                        Some(()),
                    )),
                ),
                info::tag(
                    t(mock::M4_TAGS[1].0, mock::M4_TAGS[1].1),
                    Some(Action::new(
                        Icon::Close,
                        t("Remove tag", "إزالة الوسم"),
                        "",
                        Some(()),
                    )),
                ),
                info::add(t("Tag", "وسم"), "T", Some(())),
            ])],
        ),
        info::section(
            t("Albums", "الألبومات"),
            vec![info::pills(vec![
                info::tag(t(mock::M4_ALBUM.0, mock::M4_ALBUM.1), None),
                info::add(t("Add", "إضافة"), "", Some(())),
            ])],
        ),
    ];
    info::panel(
        t("Info", "المعلومات"),
        Action::new(Icon::PanelRight, t("Dock", "تثبيت"), "Shift+I", Some(())).chosen(docked),
        Action::new(Icon::Close, t("Close", "إغلاق"), "Esc", Some(())),
        body,
    )
}

/// The panel at the window's end edge: below the top bar, `GUTTER` from the end and bottom.
fn panel_at_end(docked: bool) -> Element<'static, ()> {
    let g = settings::GUTTER;
    container(panel(docked))
        .padding(dir::pad(Padding {
            top: v::TOP_BAR,
            right: g,
            bottom: g,
            left: 0.0,
        }))
        .width(Fill)
        .height(Fill)
        .align_x(dir::end())
        .into()
}

/// viewer/info: the panel over the media; the next button moves clear of it.
fn info_open() -> Element<'static, ()> {
    let mut b = Bar::fitted(fit_percent(M1_PX.width, M1_PX.height, REVIEW));
    b.info_open = true;
    b.favourite = true;
    let clear = info::WIDTH + settings::GUTTER;
    stack![
        fitted(Stage::Theme, m1(), M1_PX, REVIEW, true),
        container(sides()).padding(dir::pad(Padding::ZERO.right(clear))),
        container(top(m1_name(), Some(M2_INDEX))).align_top(Fill),
        bar::bottom(viewer_bar(&b)),
        panel_at_end(false),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// viewer/info-docked: the image refitted beside the docked panel.
fn info_docked() -> Element<'static, ()> {
    let room = Size::new(
        REVIEW.width - info::WIDTH - 2.0 * settings::GUTTER,
        REVIEW.height,
    );
    let mut b = Bar::fitted(fit_percent(M1_PX.width, M1_PX.height, room));
    b.info_open = true;
    b.favourite = true;
    let area = stack![
        fitted(Stage::Theme, m1(), M1_PX, room, true),
        sides(),
        bar::bottom(viewer_bar(&b)),
    ]
    .width(Fill)
    .height(Fill);
    let g = settings::GUTTER;
    let row = dir::row(vec![
        area.into(),
        container(panel(true))
            .padding(dir::pad(Padding {
                top: v::TOP_BAR,
                right: g,
                bottom: g,
                left: g,
            }))
            .height(Fill)
            .into(),
    ])
    .width(Fill)
    .height(Fill);
    stack![
        media::stage(Stage::Theme, Space::new()),
        row,
        container(top(m1_name(), Some(M2_INDEX))).align_top(Fill),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// viewer/zoom-100: a 24 MP night photo at 100 %, the zoom menu open, the minimap.
fn zoom_100() -> Element<'static, ()> {
    // 6000 × 4000 at 100 %: the window shows 1280 × 800 of it, the part right of the centre
    let (iw, ih) = (6000.0_f32, 4000.0_f32);
    let whole = mock::photo(M5.0, M5.1, Size::new(iw / 24.0, ih / 24.0));
    let view = Rectangle {
        x: 0.30,
        y: 0.64,
        width: REVIEW.width / iw,
        height: REVIEW.height / ih,
    };
    let detail = crop(M5, (iw as u32, ih as u32), view);
    let menu = option_list::floating_menu_width(
        200.0,
        vec![
            option_list::floating_item(
                t("Fit", "ملاءمة"),
                false,
                Some("0".into()),
                false,
                false,
                (),
            ),
            option_list::floating_item(t("Fill", "ملء"), false, None, false, false, ()),
            option_list::floating_item("100%", true, Some("1".into()), false, true, ()),
            option_list::floating_item("200%", false, Some("2".into()), false, false, ()),
            option_list::floating_separator(),
            option_list::floating_item(t("Custom…", "مخصّص…"), false, None, false, false, ()),
        ],
    );
    let toolbar = column![
        container(menu).width(Fill).align_x(dir::start()),
        viewer_bar(&Bar::fitted("100%".into())),
    ]
    .spacing(widget_e::WIDGET_GAP)
    .width(Length::Shrink);
    let minimap = container(bar::minimap(whole, iw / ih, 168.0, view))
        .padding(dir::pad(Padding {
            top: 0.0,
            right: v::EDGE,
            bottom: v::EDGE,
            left: 0.0,
        }))
        .width(Fill)
        .height(Fill)
        .align_x(dir::end())
        .align_y(iced::alignment::Vertical::Bottom);
    stack![
        chrome(
            media::scrims(media::cover(detail), true, true),
            (t(mock::FILES[13], mock::FILES[13]), Some((17, 128))),
            toolbar.into(),
            true
        ),
        minimap,
    ]
    .into()
}

/// viewer/transparent: a PNG with alpha on the checker.
fn transparent() -> Element<'static, ()> {
    chrome(
        fitted(
            Stage::Checker,
            transparent_mark(900),
            Size::new(900.0, 900.0),
            REVIEW,
            false,
        ),
        ("lucidra-mark.png", Some((12, 40))),
        viewer_bar(&Bar::fitted("89%".into())),
        true,
    )
}

/// viewer/error: a corrupt file, the kit's error card on the stage; the toolbar stays.
fn error() -> Element<'static, ()> {
    let card = error_card::error_card(ErrorCard {
        headline: t("Can't open this image", "تعذّر فتح هذه الصورة").into(),
        hint: t(
            "The file is damaged or incomplete. The others in this folder still open.",
            "الملف تالف أو غير مكتمل. بقية الملفات في هذا المجلد تُفتح كالمعتاد.",
        )
        .into(),
        detail: String::new(),
        width: 420.0,
        open: false,
        on_details: (),
        fix: Some((t("Show in folder", "إظهار في المجلد"), ())),
        retry: Some(()),
        words: error_card::Words {
            show: t("Show details", "إظهار التفاصيل"),
            hide: t("Hide details", "إخفاء التفاصيل"),
            retry: t("Open with…", "فتح باستخدام…"),
        },
    });
    let card = container(card).width(420);
    let bar = Bar {
        zoom: "—".into(),
        live: false,
        favourite: false,
        info_open: false,
    };
    chrome(
        media::stage(Stage::Theme, card),
        (M7_FILE, Some((5, 128))),
        viewer_bar(&bar),
        true,
    )
}

/// viewer/loading: a placeholder at the final aspect in the dominant colour; readout `—`.
fn loading() -> Element<'static, ()> {
    let h = REVIEW.height;
    let w = (h * M1_ASPECT).round();
    let tone = M1.0.dominant(M1.1);
    let hold = container(Space::new())
        .width(w)
        .height(h)
        .style(move |_| container::Style::default().background(tone));
    let bar = Bar {
        zoom: "—".into(),
        live: false,
        favourite: false,
        info_open: false,
    };
    chrome(
        media::stage(Stage::Theme, hold),
        (m1_name(), Some(M2_INDEX)),
        viewer_bar(&bar),
        true,
    )
}

/// viewer/ultrawide: a 32:9 wallpaper fitted (wide letterbox bands; the toolbar over the stage).
fn ultrawide() -> Element<'static, ()> {
    chrome(
        fitted(
            Stage::Theme,
            photo_aspect(Scene::Dunes, 2, 32.0 / 9.0, LONG),
            Size::new(5120.0, 1440.0),
            REVIEW,
            true,
        ),
        (mock::FILES[8], Some((9, 128))),
        viewer_bar(&Bar::fitted(fit_percent(5120.0, 1440.0, REVIEW))),
        true,
    )
}

/// viewer/trash-undo: Del moved the photo to the trash; the next one shows, and the Undo toast
/// sits 8 px above the toolbar.
fn trash_undo() -> Element<'static, ()> {
    let label = t("Moved to trash", "نُقلت إلى سلة المهملات");
    let toast = toast::with_action(
        label,
        toast::Tone::Neutral,
        lucidra_kit::tokens::radius::CARD,
        t("Undo", "تراجع"),
        (),
    );
    let size = toast::size_with_action(label, t("Undo", "تراجع"));
    let stack_bar = column![
        container(container(toast).width(size.width).height(size.height)).center_x(Fill),
        viewer_bar(&Bar::fitted(fit_percent(6000.0, 4000.0, REVIEW))),
    ]
    .spacing(widget_e::WIDGET_GAP)
    .width(Length::Shrink);
    chrome(
        fitted(
            Stage::Theme,
            photo_aspect(Scene::Sunset, 1, 1.5, LONG),
            Size::new(6000.0, 4000.0),
            REVIEW,
            true,
        ),
        (mock::FILES[1], Some((3, 127))),
        stack_bar.into(),
        true,
    )
}

/// viewer/empty: the window with no file (started without one): Open, the library, Ctrl+O.
fn empty() -> Element<'static, ()> {
    let block = empty_state::empty_state(EmptyState {
        glyph: Icon::ImagePlus,
        headline: t("Open a photo", "افتح صورة"),
        body: t(
            "Drop a file here or open one from your computer. The rest of its folder opens with it.",
            "أفلت ملفاً هنا أو افتح ملفاً من جهازك، وستُفتح معه بقية صور مجلده.",
        ),
        primary: Some((t("Open file…", "فتح ملف…"), ())),
        secondary: Some((t("Go to library", "الذهاب إلى المكتبة"), ())),
        keys: &["Ctrl", "O"],
    });
    stack![
        media::stage(Stage::Theme, Space::new()),
        empty_state::placed(block),
        container(top("", None)).align_top(Fill),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

// --- compare ---

fn compare_words() -> compare_view::Words<'static> {
    compare_view::Words {
        two: t("2-up", "صورتان"),
        four: t("4-up", "4 صور"),
        sync: t("Sync zoom and pan", "مزامنة التكبير والتحريك"),
        zoom_out: t("Zoom out", "تصغير"),
        zoom: t("Zoom", "التكبير"),
        zoom_in: t("Zoom in", "تكبير"),
        swap: t("Swap", "تبديل"),
    }
}

fn compare_sends() -> compare_view::Sends<()> {
    compare_view::Sends {
        layout: [Some(()), Some(())],
        sync: Some(()),
        zoom_out: Some(()),
        zoom: Some(()),
        zoom_in: Some(()),
        swap: Some(()),
    }
}

/// The M8 pair and two more (4-up).
fn compare_panes(n: usize, focused: Option<usize>) -> Vec<Pane<'static>> {
    let pic = |scene: Scene, seed: u64| photo_aspect(scene, seed, 4.0 / 3.0, 1280.0);
    let data: [(Scene, u64, char, &str, &str, &str); 4] = [
        (Scene::Sunset, 9, 'A', M8[0].0, M8[0].1, M8[0].2),
        (Scene::Sunset, 9, 'B', M8[1].0, M8[1].1, M8[1].2),
        (
            Scene::Sunset,
            9,
            'C',
            "IMG_1188.JPG",
            "4032 × 3024",
            "3.0 MB",
        ),
        (
            Scene::Sunset,
            9,
            'D',
            "IMG_1188-edit.jpg",
            "2016 × 1512",
            "0.9 MB",
        ),
    ];
    let (a_dims, a_size) = (data[0].4, data[0].5);
    data.into_iter()
        .take(n)
        .enumerate()
        .map(|(i, (scene, seed, letter, name, dims, size))| Pane {
            image: pic(scene, seed),
            letter,
            name,
            dimensions: dims,
            size,
            differs: (dims != a_dims, size != a_size),
            focused: focused == Some(i),
            best: None,
            stage: Stage::Theme,
        })
        .collect()
}

fn compare(layout: Layout, panes: Vec<Pane<'static>>, zoom: &str) -> Element<'static, ()> {
    stack![
        compare_view::panes(layout, v::TOP_BAR, panes),
        container(top(t("Compare", "مقارنة"), None)).align_top(Fill),
        bar::bottom(compare_view::toolbar(
            layout,
            true,
            zoom.into(),
            compare_words(),
            compare_sends(),
            None,
        )),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// viewer/compare-2up ◆: the near-identical pair, sync on, the differing size underlined.
fn compare_2up() -> Element<'static, ()> {
    compare(Layout::Two, compare_panes(2, None), "16%")
}

/// viewer/compare-4up: four photos, pane C focused.
fn compare_4up() -> Element<'static, ()> {
    compare(Layout::Four, compare_panes(4, Some(2)), "13%")
}
