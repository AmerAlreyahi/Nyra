// SPDX-License-Identifier: GPL-3.0-or-later
//! The image viewer's window (docs/specs/image-viewer.md; kit renders `design/screens/viewer-*`,
//! drawn by `crates/lucidra-design/src/screens/viewer`): the photo on the stage, fitted or zoomed
//! (`photo::Photo`), and the floating chrome over it — the top bar (back, the title pill, the
//! caption buttons), the previous / next edge buttons and the toolbar, with both scrims — plus the
//! zoom menu, the minimap, the info panel (over the media), the loading placeholder, the
//! error card and the empty state. Pure: a function of `State`.
use iced::widget::{Space, column, container, mouse_area, opaque, stack};
use iced::{Element, Fill, Length, Padding, Rectangle, Size};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::error_card::{self, ErrorCard};
use lucidra_kit::floating_toolbar::{self as bar, Action};
use lucidra_kit::header::{Caption, Event as Chrome};
use lucidra_kit::icon::Icon;
use lucidra_kit::info_panel::{self as info};
use lucidra_kit::media::{self, Stage};
use lucidra_kit::option_list;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, viewer as v, widget_e};
use lucidra_kit::{chrome, dir, field, focus, glass, text, toast};
use lucidra_media::image::Error;
use lucidra_media::image::heic::Missing;

use super::photo::Photo;
use crate::app::{Message, State};
use crate::fades::{Fades, chrome as ride, faded};
use crate::i18n::{self, Strings};
use crate::viewer::anim::AnimNote;
use crate::viewer::files::{self, Act, Line};
use crate::viewer::{Go, Msg, Stage as Level, Viewer, Wrap, region, zoom};
use lucidra_kit::anim::Edge;

mod slideshow;
pub use self::slideshow::interval_label;

/// The title pill's widest name (the design's 420 px room).
const TITLE_ROOM: f32 = 420.0;
/// The zoom menu's width and the minimap's.
const MENU_W: f32 = 200.0;
const MINIMAP_W: f32 = 168.0;
/// The wrap note's distance from the window's bottom (above the toolbar).
const NOTE_LIFT: f32 = 96.0;
/// The error card's width (design `viewer/error`).
const CARD_W: f32 = 420.0;

fn vm(m: Msg) -> Message {
    Message::Viewer(m)
}

/// The whole Viewer window.
pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let vw = &state.viewer;
    let settings = &state.settings.viewer;
    let slot = vw.slot();
    let chrome_on = vw.chrome && !vw.zen;
    // (it fades out when it hides and in when it comes back: CHROME_OUT / CHROME_IN)
    let alpha = Fades::alpha(&state.fades.viewer, chrome_on);
    let chrome = alpha > 0.0;
    // the stage: what lies under the photo; a transparent one keeps the theme's own, with a soft
    // accent glow over it (no checkerboard, docs/specs/viewer-transparent.md)
    let stage_kind = Stage::Theme;
    let glows = slot.is_some_and(|s| s.alpha && s.level.is_some());
    // (the window's edge to the panel's far side: the edge button keeps its own inset from there;
    // it glides clear as the panel comes in)
    let panel_room = (info::WIDTH + v::EDGE) * Fades::alpha(&state.fades.info, settings.info);
    // the photo's area as its stage widget last reported it
    let area = vw.viewport;
    let mut layers: Vec<Element<'a, Message>> = vec![media::stage(stage_kind, Space::new())];
    if glows {
        layers.push(lucidra_kit::glow::window());
    }
    if vw.slideshow.active {
        let controls_on = vw.slideshow.controls;
        let ss_alpha = Fades::alpha(&state.fades.viewer, controls_on);
        layers.push(slideshow::photo_layer(state, stage_kind));
        layers.push(match ss_alpha > 0.0 {
            true => ride(ss_alpha, Edge::Bottom, || {
                slideshow::control_layer(state, s)
            }),
            false => Space::new().into(),
        });
        return glass::scope(focus::scope(stack(layers).width(Fill).height(Fill)));
    }
    if vw.files.is_empty() {
        layers.push(empty_state::placed(empty_state::empty_state(EmptyState {
            glyph: Icon::ImagePlus,
            headline: s.v_open_photo,
            body: s.v_open_photo_d,
            primary: Some((s.v_open_file, Message::Open)),
            secondary: Some((s.v_go_library, vm(Msg::Library))),
            keys: &["Ctrl", "O"],
        })));
        layers.push(container(top(state, s, "", None)).align_top(Fill).into());
        return stack(layers).width(Fill).height(Fill).into();
    }
    // (the photo a step is leaving lies under the new one, drawn only)
    let mut area_layers: Vec<Element<'a, Message>> = vec![Photo::leaving(state).into()];
    let arriving = match vw.sliding(state.now) {
        true => vw.slide.entering(state.now),
        false => lucidra_kit::anim::SlideLook {
            alpha: 1.0,
            dx: 0.0,
        },
    };
    match slot {
        Some(slot) if slot.error.is_some() => {
            let e = slot.error.as_ref().expect("checked");
            area_layers.push(container(error(e, s, vw)).center(Fill).into());
        }
        Some(slot) if slot.level.is_some() => {
            let level = slot.level.as_ref().expect("checked");
            let z = vw.zoom().unwrap_or(1.0);
            let mut photo = Photo::from_slot(
                vw,
                slot,
                media::stage_colour(stage_kind),
                vw.pointer_hidden(),
            )
            .unwrap_or_else(Photo::empty);
            photo.spin = vw.spin_at(state.now);
            photo.sharp = level.stage == Level::Full && z >= 2.0;
            photo.dx = arriving.dx;
            photo.opacity = arriving.alpha;
            area_layers.push(photo.into());
            // the scrims over the photo only (where it is), while the chrome shows
            if chrome
                && !slot.alpha
                && let Some(turned) = vw.turned()
            {
                let r = vw.shown_view().rect(turned, area, vw.scale);
                area_layers.push(faded(alpha, || scrims_over(r, area)));
            }
        }
        Some(slot) if slot.header.is_some() => {
            // loading: a placeholder at the final aspect (the stage's colour, no spinner)
            let h = slot.header.expect("checked");
            let fit =
                zoom::fit(Size::new(h.width as f32, h.height as f32), area, vw.scale) / vw.scale;
            let (w, hh) = (
                (h.width as f32 * fit).round(),
                (h.height as f32 * fit).round(),
            );
            let hold = container(Space::new())
                .width(w)
                .height(hh)
                .style(|_| container::Style::default().background(c().track));
            area_layers.push(container(hold).center(Fill).into());
            area_layers.push(Photo::empty().into());
        }
        _ => area_layers.push(Photo::empty().into()),
    }
    let several = vw.files.len() > 1;
    // (the chrome's layers are always there, an empty space when clear: the tree keeps its shape
    // while the bars come and go, AC-ML-5)
    area_layers.push(match chrome && several {
        true => faded(alpha, || match settings.info {
            // the next button moves clear of the panel over the media
            true => container(sides(state, s, alpha))
                .padding(dir::pad(Padding::ZERO.right(panel_room)))
                .into(),
            false => sides(state, s, alpha),
        }),
        false => Space::new().into(),
    });
    area_layers.push(match chrome {
        true => ride(alpha, Edge::Bottom, || toolbar_layer(state, s)),
        false => Space::new().into(),
    });
    area_layers.push(match chrome {
        true => ride(alpha, Edge::Bottom, || {
            crate::notes::drawn(
                &state.notes.minimap,
                vw.minimap_shown().then_some(()),
                state.now,
                |_| minimap(state).unwrap_or_else(|| Space::new().into()),
            )
        }),
        false => Space::new().into(),
    });
    // (flow 7 §3.3: the photo's menu; the error card's is Show in folder only)
    let place = match slot.is_some_and(|s| s.error.is_some()) {
        true => crate::context::Place::ViewerError,
        false => crate::context::Place::ViewerImage,
    };
    layers.push(lucidra_kit::context_menu::area(
        stack(area_layers).width(Fill).height(Fill),
        false,
        move |at, key| Message::Ctx(crate::context::Msg::Open(place.clone(), at, key)),
    ));
    layers.push(match chrome {
        true => {
            let name = vw
                .current()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let position = several.then(|| (vw.index + 1, vw.files.len()));
            ride(alpha, Edge::Top, || {
                container(column![
                    top(state, s, &name, position),
                    rename_refused(state, s)
                ])
                .align_top(Fill)
                .into()
            })
        }
        false => Space::new().into(),
    });
    // the info panel comes in from its edge and goes out softly (`PANEL`); its slot is always
    // there so the tree keeps its shape (AC-ML-5)
    layers.push(match state.fades.info.visible() || settings.info {
        true => panel_at_end(state, s),
        false => Space::new().into(),
    });
    // "Back to the first photo": a step wrapped round the folder (AC-UXF-4); it rises in and
    // fades out as a copy (its slot is always there: AC-ML-5)
    layers.push(crate::notes::drawn(
        &state.notes.wrap,
        vw.note.map(|(_, w)| w),
        state.now,
        |wrap| {
            let words = match wrap {
                Wrap::First => s.v_wrap_first,
                Wrap::Last => s.v_wrap_last,
            };
            container(chrome::text_bar(
                text::own(Role::ROW_TITLE, words).color(c().text),
            ))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .align_bottom(Fill)
            .padding(Padding::ZERO.bottom(NOTE_LIFT))
            .into()
        },
    ));
    // "Moved to trash · Undo" (design `viewer/trash-undo`), or why a trash or an Undo failed
    layers.push(files_note(state, s));
    // Paused animation frame chip ("12 / 48", AC-AN-2) and quiet mid-way error note (AC-AN-4).
    layers.push(anim_overlay(state, s));
    if let Some(menu) = super::context::layer(state, lucidra_kit::context_menu::Face::Glass, s) {
        layers.push(menu);
    }
    // (one frame of glass per draw: the photo registers what lies behind the chrome)
    glass::scope(focus::scope(stack(layers).width(Fill).height(Fill)))
}

impl Photo {
    /// The photo a step left, drawn only (no pointer), or nothing: its slot stays in the stack so
    /// the tree keeps its shape.
    fn leaving(state: &State) -> Photo {
        let vw = &state.viewer;
        let look = vw.slide.leaving(state.now);
        match &vw.ghost {
            Some(g) if vw.sliding(state.now) => {
                Photo::from_ghost(g, vw.scale, iced::Color::TRANSPARENT, look.dx, look.alpha)
            }
            _ => Photo {
                live: false,
                ..Photo::empty()
            },
        }
    }
}

/// The kit's scrims laid over the part of the stage the photo covers (`r`, stage px).
fn scrims_over<'a>(r: Rectangle, area: Size) -> Element<'a, Message> {
    let x0 = r.x.max(0.0);
    let y0 = r.y.max(0.0);
    let x1 = (r.x + r.width).min(area.width);
    let y1 = (r.y + r.height).min(area.height);
    let (w, h) = ((x1 - x0).max(0.0), (y1 - y0).max(0.0));
    container(
        container(media::scrims(Space::new().width(w).height(h), true, true))
            .width(w)
            .height(h),
    )
    .padding(Padding {
        top: y0,
        left: x0,
        right: 0.0,
        bottom: 0.0,
    })
    .width(Fill)
    .height(Fill)
    .into()
}

/// The Viewer toolbar (design `viewer_bar`): [− zoom +] [rotate flip ♡] [info compare
/// slideshow] [trash more] [full screen]. The actions of later PRs stay in place, dimmed (spec differences).
fn toolbar<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let vw = &state.viewer;
    let live = vw.zoom().is_some();
    let when = |m: Msg| live.then(|| vm(m));
    let readout = match vw.zoom() {
        Some(z) => zoom::percent(z),
        None => "—".into(),
    };
    let turn = vw.turn();
    // rotate, flip and the heart (AC-FAV-1: on = a favourite, drawn filled in the accent colour;
    // none for a photo outside the library, which has no asset to mark: AC-UXF-7)
    let theirs = vw
        .current()
        .is_some_and(|p| lucidra_core::remote::is_remote(p));
    // (neither rotate nor trash for a server's photo: Nyra does not change its file, AC-IMM-11)
    let mut edit = vec![];
    if !theirs {
        let turn = when(Msg::Rotate(true));
        edit.push(bar::action(Action::new(
            Icon::RotateCw,
            s.v_rotate,
            "R",
            turn,
        )));
    }
    edit.push(bar::action(
        Action::new(Icon::FlipHorizontal, s.v_flip, "", when(Msg::Flip)).on(turn.flip),
    ));
    if let Some((_, on)) = vw.current().and_then(|p| state.library.favorite_at(p)) {
        let label = match on {
            true => s.m_remove_favorite,
            false => s.m_add_favorite,
        };
        edit.push(bar::action(
            Action::new(Icon::Heart, label, "Ctrl+D", Some(vm(Msg::Favourite))).on(on),
        ));
    }
    let full = match vw.fullscreen {
        true => (Icon::ExitFullscreen, s.p_exit_fullscreen),
        false => (Icon::Fullscreen, s.p_fullscreen),
    };
    bar::toolbar(vec![
        bar::segment(vec![
            // (no tooltips on zoom ±: everyone knows them, owner 2026-12-07)
            bar::bare(Action::new(
                Icon::ZoomOut,
                s.v_zoom_out,
                "−",
                when(Msg::ZoomOut),
            )),
            bar::readout(readout, s.v_zoom, when(Msg::Menu)),
            bar::bare(Action::new(
                Icon::ZoomIn,
                s.v_zoom_in,
                "+",
                when(Msg::ZoomIn),
            )),
        ]),
        bar::segment(edit),
        bar::segment(vec![
            bar::action(
                Action::new(Icon::Info, s.v_info, "I", Some(vm(Msg::Info)))
                    .on(state.settings.viewer.info),
            ),
            bar::action(Action::new(
                Icon::Presentation,
                s.v_slideshow,
                "F5",
                live.then(|| vm(Msg::Slideshow(crate::viewer::slideshow::Msg::Start))),
            )),
            // ponytail: compare (Icon::Columns2, s.v_compare) and ⋯ (Icon::More, s.w_more) are
            // hidden until they are built (AC-UXF-7); a group with no button is not drawn.
        ]),
        // (trash is built, TR; the design's [trash more] group has ⋯ hidden until it is built)
        bar::segment(match theirs {
            true => vec![],
            false => vec![bar::action(Action::new(
                Icon::Trash,
                s.v_trash,
                "Del",
                Some(vm(Msg::Files(Act::Ask))),
            ))],
        }),
        // (last, as in the Player and the Windows Photos app: owner 2026-12-23)
        bar::segment(vec![bar::action(Action::new(
            full.0,
            full.1,
            "F",
            Some(vm(Msg::Fullscreen)),
        ))]),
    ])
}

/// The toolbar at the bottom centre (the zoom menu above it while open); hovering it keeps
/// the chrome shown.
fn toolbar_layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let vw = &state.viewer;
    let bar_el = toolbar(state, s);
    // (the menu's slot is always in the column, so the toolbar keeps its place in the tree)
    let menu = crate::notes::drawn(
        &state.notes.zoom_menu,
        vw.menu.then_some(()),
        state.now,
        |_| {
            container(zoom_menu(state, s))
                .width(Fill)
                .align_x(dir::start())
                .padding(Padding::ZERO.bottom(widget_e::WIDGET_GAP))
                .into()
        },
    );
    let body: Element<'a, Message> = column![menu, bar_el].width(Length::Shrink).into();
    // (`opaque`: a press on the tray's gaps or padding is the chrome's, not a click on the photo
    // under it, which would hide every control: AC-UXF-1)
    bar::bottom(
        mouse_area(opaque(body))
            .on_enter(vm(Msg::Over(region::TOOLBAR, true)))
            .on_exit(vm(Msg::Over(region::TOOLBAR, false))),
    )
}

/// The zoom menu (design `viewer/zoom-100`): Fit, Fill, 100 %, 200 % (the shown one checked).
fn zoom_menu<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let vw = &state.viewer;
    let z = vw.zoom().unwrap_or(1.0);
    let is = |m: zoom::Mode| vw.view.mode == m;
    let near = |t: f32| matches!(vw.view.mode, zoom::Mode::Scale(_)) && (z - t).abs() < 1e-3;
    chrome::menu(
        MENU_W,
        vec![
            option_list::floating_item(
                s.v_fit,
                is(zoom::Mode::Fit),
                Some("0".into()),
                false,
                is(zoom::Mode::Fit),
                vm(Msg::Zoom(zoom::Mode::Fit)),
            ),
            option_list::floating_item(
                s.v_fill,
                is(zoom::Mode::Fill),
                Some("Shift+0".into()),
                false,
                is(zoom::Mode::Fill),
                vm(Msg::Zoom(zoom::Mode::Fill)),
            ),
            option_list::floating_item(
                "100%",
                near(1.0),
                Some("1".into()),
                false,
                near(1.0),
                vm(Msg::Zoom(zoom::Mode::Scale(1.0))),
            ),
            option_list::floating_item(
                "200%",
                near(2.0),
                Some("2".into()),
                false,
                near(2.0),
                vm(Msg::Zoom(zoom::Mode::Scale(2.0))),
            ),
            option_list::floating_item(
                s.v_lock_zoom,
                state.settings.viewer.lock_zoom,
                None,
                false,
                false,
                vm(Msg::LockZoom),
            ),
        ],
    )
}

/// The minimap while the image is larger than the stage (not while it is turned: the map shows
/// the image as stored).
fn minimap<'a>(state: &'a State) -> Option<Element<'a, Message>> {
    let vw = &state.viewer;
    // (a minimap on its way out is drawn from the same data: the zoom only just fell)
    let image = vw.turned()?;
    // (the view as drawn: during a zoom glide the mark follows the picture)
    let shown = vw.shown_view();
    let level = vw.slot()?.level.as_ref()?;
    let visible = shown.visible(image, vw.viewport, vw.scale);
    Some(
        container(
            mouse_area(opaque(bar::minimap(
                level.handle.clone(),
                image.width / image.height,
                MINIMAP_W,
                visible,
            )))
            .on_enter(vm(Msg::Over(region::MINIMAP, true)))
            .on_exit(vm(Msg::Over(region::MINIMAP, false))),
        )
        .padding(dir::pad(Padding {
            top: 0.0,
            right: v::EDGE,
            bottom: v::EDGE,
            left: 0.0,
        }))
        .width(Fill)
        .height(Fill)
        .align_x(dir::end())
        .align_y(iced::alignment::Vertical::Bottom)
        .into(),
    )
}

/// The toast over the toolbar, 8 px above it (design `viewer/trash-undo`): "Moved to trash · Undo"
/// (a count for several, "Renamed · Undo" for a rename), or the failure's line. Its slot is always
/// there, empty at rest (AC-ML-5).
fn files_note<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let lift = v::EDGE + chrome_h() + widget_e::WIDGET_GAP;
    crate::notes::drawn(
        &state.notes.files,
        state
            .viewer
            .shown
            .then(|| state.viewer.edits.line())
            .flatten(),
        state.now,
        |line| {
            let words = files::words::line(line, s);
            let pill: Element<'a, Message> = match line {
                Line::Undo { .. } | Line::Wallpaper { undo: true } => {
                    let at = toast::size_with_action(&words, s.v_undo);
                    container(toast::with_action(
                        words,
                        toast::Tone::Neutral,
                        lucidra_kit::tokens::radius::CARD,
                        s.v_undo,
                        vm(Msg::Files(Act::Undo)),
                    ))
                    .width(at.width)
                    .height(at.height)
                    .into()
                }
                // (the OS did not say what it replaced: nothing to put back, so no Undo, AC-WP-4)
                Line::Wallpaper { undo: false } => toast::toast(
                    words,
                    toast::Tone::Neutral,
                    lucidra_kit::tokens::radius::CARD,
                ),
                Line::Failed(..) => {
                    toast::toast(words, toast::Tone::Error, lucidra_kit::tokens::radius::CARD)
                }
            };
            container(pill)
                .width(Fill)
                .height(Fill)
                .center_x(Fill)
                .align_bottom(Fill)
                .padding(Padding::ZERO.bottom(lift))
                .into()
        },
    )
}

/// A bar's height (the toolbar the toast stands on).
fn chrome_h() -> f32 {
    lucidra_kit::tokens::chrome::HEIGHT
}

/// The name field in the title pill (F2): the name as typed, Enter renames, Esc cancels.
fn rename_field<'a>(
    r: &'a files::Renaming,
    position: Option<(usize, usize)>,
) -> Element<'a, Message> {
    let rtl = dir::rtl();
    let input = field::input("", &r.text, false, r.refused.is_some())
        .id(files::FIELD_ID)
        .on_input(|t| vm(Msg::Files(Act::Edit(t))))
        .on_submit(vm(Msg::Files(Act::Commit)))
        .align_x(match rtl {
            true => iced::alignment::Horizontal::Right,
            false => iced::alignment::Horizontal::Left,
        })
        .width(TITLE_ROOM);
    let mut line: Vec<Element<'a, Message>> = vec![input.into()];
    if let Some((at, of)) = position {
        line.push(
            text::own(lucidra_kit::tokens::Role::FIGURE, format!("{at} / {of}"))
                .color(c().text_sub)
                .wrapping(iced::widget::text::Wrapping::None)
                .into(),
        );
    }
    chrome::text_bar(dir::row(line).spacing(10.0).align_y(iced::Center))
}

/// Why the last Enter changed nothing, under the name field.
fn rename_refused<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let Some(why) = state
        .viewer
        .edits
        .renaming
        .as_ref()
        .and_then(|r| r.refused.as_ref())
    else {
        return Space::new().into();
    };
    // (under the pill: past the back button, as far in as the pill starts)
    let start = v::EDGE + chrome_h() + widget_e::WIDGET_GAP;
    container(toast::toast(
        files::words::failure(why, s),
        toast::Tone::Error,
        lucidra_kit::tokens::radius::CARD,
    ))
    .width(Fill)
    .align_x(dir::start())
    .padding(dir::pad(Padding::ZERO.left(start)))
    .into()
}

/// The top bar: back and the title pill at the start, the caption buttons at the end; its free
/// space drags the window (ADR 0009). macOS keeps its own traffic lights.
fn top<'a>(
    state: &'a State,
    s: &'static Strings,
    name: &str,
    position: Option<(usize, usize)>,
) -> Element<'a, Message> {
    let mut start: Vec<Element<'a, Message>> = Vec::new();
    if cfg!(target_os = "macos") {
        start.push(Space::new().width(super::TRAFFIC_LIGHTS_W - 12.0).into());
    }
    start.push(bar::glass(Action::new(
        Icon::Back.directed(),
        s.v_back,
        if state.rtl() { "Alt+→" } else { "Alt+←" },
        Some(vm(Msg::Library)),
    )));
    match &state.viewer.edits.renaming {
        // F2: the name is a field (design-silent: the pill's own look, the field inside it)
        Some(r) => start.push(rename_field(r, position)),
        None if !name.is_empty() => {
            // (a transparent picture says so in its pill, after the position)
            let tag = state
                .viewer
                .slot()
                .is_some_and(|s| s.alpha && s.level.is_some())
                .then_some(s.v_transparent);
            start.push(bar::title_tagged(name, position, TITLE_ROOM, tag))
        }
        None => {}
    }
    let end: Vec<Element<'a, Message>> = match cfg!(target_os = "macos") {
        true => Vec::new(),
        false => {
            let maximised = state.settings.window.maximized;
            vec![bar::captions(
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
    mouse_area(bar::top_bar(start, end))
        .on_press(Message::Chrome(Chrome::Caption(Caption::Drag)))
        .on_enter(vm(Msg::Over(region::TOP, true)))
        .on_exit(vm(Msg::Over(region::TOP, false)))
        .into()
}

/// The previous / next edge buttons (dimmed at the ends: no wrap).
fn sides<'a>(state: &'a State, s: &'static Strings, alpha: f32) -> Element<'a, Message> {
    let vw = &state.viewer;
    let (back_key, next_key) = match state.rtl() {
        false => ("←", "→"),
        true => ("→", "←"),
    };
    let wrap = state.settings.viewer.loop_ends;
    let to = |go: Go| vw.target(go, wrap).map(|_| vm(Msg::Go(go)));
    // (each button its own hover region: the full-width row itself must not count as chrome)
    // (each rides out toward its own edge while the chrome shows and hides)
    let held = |button: Element<'a, Message>, edge: Edge| -> Element<'a, Message> {
        lucidra_kit::fade::drawn(
            1.0,
            lucidra_kit::anim::bar_shift(alpha, edge),
            mouse_area(button)
                .on_enter(vm(Msg::Over(region::SIDES, true)))
                .on_exit(vm(Msg::Over(region::SIDES, false)))
                .into(),
        )
    };
    bar::sides(
        Some(held(
            bar::nav(false, s.v_previous, back_key, to(Go::Previous)),
            Edge::Start,
        )),
        Some(held(
            bar::nav(true, s.v_next, next_key, to(Go::Next)),
            Edge::End,
        )),
    )
}

/// What the card says is missing for a HEIC (AC-HC-5): the full text on the first card of the
/// session, a short line on the others.
fn heic_words(m: Missing, s: &'static Strings, vw: &Viewer) -> &'static str {
    if !vw.hint_here(m) {
        return s.v_heic_again;
    }
    match (vw.decoder_store, m) {
        (true, Missing::Codec) => s.v_heic_win,
        (true, Missing::Hevc) => s.v_heic_win_hevc,
        (false, Missing::Codec) => s.v_heic_pkg,
        (false, Missing::Hevc) => s.v_heic_pkg_hevc,
    }
}

/// The error card on the stage (design `viewer/error`).
fn error<'a>(e: &Error, s: &'static Strings, vw: &Viewer) -> Element<'a, Message> {
    let theirs = vw
        .current()
        .is_some_and(|p| lucidra_core::remote::is_remote(p));
    let (headline, hint) = match e {
        Error::Unsupported(ext) => (
            i18n::fmt(s.v_unsupported, &[&ext]),
            s.v_unsupported_d.to_string(),
        ),
        Error::Io(_) if theirs => (s.v_cant_open.to_string(), s.srv_photo_offline.to_string()),
        Error::Denied if theirs => (s.v_cant_open.to_string(), s.srv_wrong_key.to_string()),
        Error::Missing => (s.v_cant_open.to_string(), s.v_missing.to_string()),
        Error::Denied => (s.v_cant_open.to_string(), s.v_denied.to_string()),
        Error::TooLarge => (s.v_cant_open.to_string(), s.v_too_large.to_string()),
        Error::Empty => (s.v_cant_open.to_string(), s.v_empty.to_string()),
        Error::NoDecoder(m) => (s.v_cant_open.to_string(), heic_words(*m, s, vw).to_string()),
        _ => (s.v_cant_open.to_string(), s.v_damaged.to_string()),
    };
    let reveal = !theirs && !matches!(e, Error::Missing | Error::NoDecoder(_));
    // the link to the extension: the first HEIC card of the session, where there is a Store
    let get = match e {
        Error::NoDecoder(m) if vw.decoder_store && vw.hint_here(*m) => {
            Some((s.v_get_extension, vm(Msg::GetDecoder)))
        }
        _ => None,
    };
    let card = error_card::error_card(ErrorCard {
        mark: lucidra_kit::icon::Icon::Alert,
        headline,
        hint,
        // the design's card: the cause in words, no "Show details" (the decoder's words go to
        // the log; with no detail the card has no details button, so this is never sent)
        detail: String::new(),
        width: CARD_W,
        open: false,
        on_details: vm(Msg::MenuClose),
        fix: get.or_else(|| reveal.then_some((s.v_show_folder, vm(Msg::ShowInFolder)))),
        retry: None,
        words: error_card::Words {
            show: s.show_details,
            hide: s.hide_details,
            retry: s.try_again,
        },
    });
    container(card).width(CARD_W).into()
}

/// The info panel at the window's end edge, over the media: it rides in from the edge as it opens
/// and fades out as it closes (a leaving copy is drawn, not live).
fn panel_at_end<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let on = state.settings.viewer.info;
    let alpha = Fades::alpha(&state.fades.info, on);
    let shift = lucidra_kit::anim::from_end(
        state
            .fades
            .info
            .shift(lucidra_kit::motion::PANEL_ENTER, iced::Point::ORIGIN),
    );
    let body = crate::fades::layer(alpha, shift, || opaque(panel(state, s)))
        .unwrap_or_else(|| Space::new().into());
    let body = match on {
        true => body,
        false => lucidra_kit::context_menu::inert(body),
    };
    container(body)
        .padding(dir::pad(Padding {
            top: v::TOP_BAR,
            right: v::EDGE,
            bottom: v::EDGE,
            left: 0.0,
        }))
        .width(Fill)
        .height(Fill)
        .align_x(dir::end())
        .into()
}

/// The info panel (design `viewer/info`): the name, the histogram, File, Camera, Location; rows
/// that are not known are left out, and sections with no row.
fn panel<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let vw = &state.viewer;
    let slot = vw.slot();
    let name = vw
        .current()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let meta = slot.and_then(|s| s.meta.clone()).unwrap_or_default();
    let mut body: Vec<Element<'a, Message>> = vec![info::name(&name, None)];
    body.push(info::histogram(slot.and_then(|s| s.histogram.clone())));
    let mut file = Vec::new();
    if let Some(taken) = meta
        .taken
        .as_deref()
        .and_then(|t| taken_text(t, s, state.rtl()))
    {
        file.push(info::row(s.v_taken, info::value(taken, false)));
    }
    if let Some(h) = slot.and_then(|s| s.header) {
        file.push(info::row(
            s.v_size,
            info::value(
                format!("{} × {} · {}", h.width, h.height, megabytes(h.file_bytes)),
                true,
            ),
        ));
    }
    if let Some(server) = vw.current().and_then(|p| state.server_name(p)) {
        file.push(info::row(
            s.srv_server,
            info::value(server.to_string(), true),
        ));
    } else if let Some(path) = vw.current() {
        file.push(info::row(
            s.v_path,
            info::path(
                &path.to_string_lossy(),
                Action::new(Icon::Copy, s.v_copy_path, "", Some(vm(Msg::CopyPath))),
            ),
        ));
    }
    body.push(info::section(s.sec_file, file));
    let mut camera = Vec::new();
    if let Some(c) = meta.camera.clone() {
        camera.push(info::row(s.v_camera, info::value(c, false)));
    }
    if let Some(l) = meta.lens.clone() {
        camera.push(info::row(s.v_lens, info::value(l, false)));
    }
    if let Some(e) = meta.exposure_line() {
        camera.push(info::row(s.v_exposure, info::value(e, true)));
    }
    if let Some(f) = meta.focal_line() {
        camera.push(info::row(s.v_focal, info::value(f, true)));
    }
    if !camera.is_empty() {
        body.push(info::section(s.sec_camera, camera));
    }
    if let Some(g) = meta.gps_line() {
        body.push(info::section(
            s.sec_location,
            vec![info::row(s.v_coordinates, info::value(g, true))],
        ));
    }
    // (over the media only: its docked mode is gone, owner 2026-12-07)
    let close = Action::new(Icon::Close, s.close, "Esc", Some(vm(Msg::CloseInfo)));
    info::over_media(s.v_info, close, body)
}

/// Paused animation frame chip (`"12 / 48"`, AC-AN-2) and quiet mid-way error note (AC-AN-4),
/// reusing the Viewer's existing `chrome::text_bar` pill widget.
fn anim_overlay<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let vw = &state.viewer;
    let chip = vw.anim.frame_chip_label();
    let note = vw.anim.note;
    if chip.is_none() && note.is_none() {
        return Space::new().into();
    }
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    if let Some(AnimNote::FrameError) = note {
        items.push(chrome::text_bar(
            text::own(Role::ROW_TITLE, s.v_anim_error).color(c().text),
        ));
    }
    if let Some(label) = chip {
        items.push(chrome::text_bar(
            text::own(Role::META_STRONG, label).color(c().text),
        ));
    }
    container(column(items).spacing(8).align_x(iced::Center))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(Padding::ZERO.bottom(NOTE_LIFT))
        .into()
}

/// `3.1 MB` (decimal megabytes, one decimal; kilobytes below 1 MB).
pub fn megabytes(bytes: u64) -> String {
    match bytes < 1_000_000 {
        true => format!("{} KB", bytes.div_ceil(1000)),
        false => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

/// `2025-06-14 18:42` as the design writes it: `14 Jun 2025, 18:42` (Arabic: the month's name,
/// Western digits, the Arabic comma; spec §6.3).
pub fn taken_text(t: &str, s: &'static Strings, rtl: bool) -> Option<String> {
    let (date, time) = t.split_once(' ')?;
    let mut parts = date.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    let months = s.v_months;
    let month = months
        .split(' ')
        .nth(m.parse::<usize>().ok()?.checked_sub(1)?)?;
    let day = d.trim_start_matches('0');
    let comma = if rtl { '،' } else { ',' };
    Some(format!("{day} {month} {y}{comma} {time}"))
}
