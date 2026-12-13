// SPDX-License-Identifier: GPL-3.0-or-later
//! The one floating widget over media (owner 2026-12-07: "we can't use many widget looks, we
//! have to standardise"; spec `docs/specs/chrome-and-scale.md`). Every piece of chrome that
//! floats over a photo or a video — the top bar's round buttons, title pill and caption pill, the
//! previous / next edge buttons, the toolbar, the minimap, the info panel over the photo, the
//! Player's controls card and menus — is a [`surface`]:
//!
//! - **one material:** Liquid Glass (ADR 0008: refraction and a 13 pt frost of what lies behind,
//!   a dark face, no shadow) where the renderer can draw it (`glass`), else today's `GLASS`
//!   translucent fill — the same shape, the same hairline, so nothing moves between the two;
//! - **one corner** (`tokens::chrome::RADIUS`: a bar is a capsule, a panel has the same corner),
//!   **one bar height** (`HEIGHT` 44: the edge buttons the owner liked), **one hairline**
//!   (`media::CHROME_RIM`), **one padding rule** (`PAD` round a bar's 34 px buttons,
//!   `PANEL_PAD` inside a panel) and **one inset** from the window (`viewer::EDGE`);
//! - **one surface per widget:** a bar's groups are parted by [`divider`]s inside the same glass
//!   ([`bar`]), never separate pills (the owner disliked the segmented toolbar).
//!
//! The glass face follows the theme it is drawn in (owner 2026-12-07): light themes get a light
//! face with the theme's dark labels, dark themes a dark face with light labels. The Player's
//! chrome is built in `media::chrome_dark` (always dark, design §9.4), so its glass is dark.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use iced::advanced::layout::Layout;
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::Tree;
use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill, Rectangle, mouse};

use super::scale::{half, len};
use super::tokens::{chrome as k, fixed, media as m, widget_e};
use super::{dir, fade, glass, themes, wrap};

/// `content` on the chrome surface with the standard corner (`RADIUS`, at most half its side).
pub fn surface<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(
        content,
        Surface {
            skin: Skin::Glass,
            radius: None,
            rim: false,
        },
    )
}

/// `content` on a round chrome surface (a round button: the radius is half its side).
pub fn round<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(
        content,
        Surface {
            skin: Skin::Glass,
            radius: Some(f32::INFINITY),
            rim: false,
        },
    )
}

/// [`round`] whose flat face is the theme's `widget` tone, as the design draws the Viewer's
/// previous / next buttons (visible on the dark letterbox in every theme).
pub fn round_solid<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(
        content,
        Surface {
            skin: Skin::Round,
            radius: Some(f32::INFINITY),
            rim: false,
        },
    )
}

/// A tray's raised group: a capsule round `content`. Under glass a translucent wash on it; flat,
/// the design's solid tone: white (`widget`) on light themes, `widget` a step lighter on dark ones.
struct Capsule;

impl<M> wrap::Hook<M> for Capsule {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let light = themes::current().light;
        let fill = match (glass::available(renderer), light) {
            // (OLED: no raised group: the capsule is the tray's own face, so over glass it is not
            // a black hole in a lighter tray; AC-OLED-4, AC-OLED-6)
            _ if themes::oled() => iced::Color::TRANSPARENT,
            (true, true) => m::CHROME_SEGMENT_LIGHT,
            (true, false) => m::CHROME_SEGMENT,
            (false, true) => themes::c().widget,
            // (a dark theme's `widget` with 4 % white: the design's lighter navy capsule)
            (false, false) => {
                let w = themes::c().widget;
                let up = |v: f32| v + (1.0 - v) * m::CHROME_CAPSULE_LIFT;
                iced::Color::from_rgb(up(w.r), up(w.g), up(w.b))
            }
        };
        let b = layout.bounds();
        renderer.fill_quad(
            Quad {
                bounds: b,
                border: Border::default().rounded(f32::INFINITY),
                ..Quad::default()
            },
            fade::apply(fill),
        );
        content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}

/// The flat face, its hairline and a bar's divider in the theme being drawn: light glass on light
/// themes, dark glass on dark ones (owner 2026-12-07: "the glass face follows the theme").
/// Inside a `fade` scope, at its opacity.
fn face() -> (iced::Color, iced::Color, iced::Color) {
    let (fill, rim, divider) = match themes::current().light {
        // (OLED: black glass, no hairline; AC-OLED-4)
        false if themes::oled() => (themes::glass(), iced::Color::TRANSPARENT, m::CHROME_DIVIDER),
        true => (
            m::CHROME_FILL_LIGHT,
            m::CHROME_RIM_LIGHT,
            m::CHROME_DIVIDER_LIGHT,
        ),
        false => (fixed::GLASS, m::CHROME_RIM, m::CHROME_DIVIDER),
    };
    (fade::apply(fill), fade::apply(rim), fade::apply(divider))
}

/// The chrome's corner for a surface of `bounds` (`RADIUS`, never more than half its side).
pub fn corner(bounds: Rectangle) -> f32 {
    half(k::RADIUS).min(bounds.width.min(bounds.height) / 2.0)
}

/// Tests: draw the flat face's rim under glass too (what AC-GS-6 leaves out).
// ponytail: a test hook in the shipped draw path (one relaxed load per surface per frame, as
// `glass::force_support`); make it a cargo feature if the draw path is ever measured on it.
static KEEP_RIM: AtomicBool = AtomicBool::new(false);

#[doc(hidden)]
pub fn keep_rim_under_glass(keep: bool) {
    KEEP_RIM.store(keep, Relaxed);
}

/// What the flat face is where there is no glass (the CPU renderer, Reduce transparency): the
/// translucent chrome face, or the design's solid theme tones (AC-UXF-9 review: the Viewer's tray
/// is the theme's `track` and the edge buttons its `widget`, `design/screens/viewer-toolbar`).
#[derive(Clone, Copy, PartialEq)]
enum Skin {
    Glass,
    Tray,
    Round,
}

struct Surface {
    skin: Skin,
    /// `None`: the standard corner; `Some(r)`: `r`, clamped to half the side.
    radius: Option<f32>,
    /// Draw the 1 px hairline / the glass's lit rim. The floating chrome over media has none
    /// (owner 2026-12-12, AC-UXF-9: "I don't want the outer borders").
    rim: bool,
}

impl<M> wrap::Hook<M> for Surface {
    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        fade::note_renderer(renderer);
        let b = layout.bounds();
        let r = match self.radius {
            Some(r) => r.min(b.width.min(b.height) / 2.0),
            None => corner(b),
        };
        // the flat face: what the CPU renderer, Reduce transparency and a glass-less GPU show,
        // and what lies under the glass where there is one (the glass covers it exactly; while
        // it fades, the glass alone, or the face would show through it)
        let (fill, rim, _) = face();
        let fill = match self.skin {
            Skin::Glass => fill,
            Skin::Tray => fade::apply(themes::c().track),
            Skin::Round => fade::apply(themes::c().widget),
        };
        // (OLED has no rim, flat or lit: AC-OLED-4, AC-OLED-6)
        let rim_on = self.rim && !themes::oled();
        let sure = glass::available(renderer);
        if !(fade::fading() && sure) {
            renderer.fill_quad(
                Quad {
                    bounds: b,
                    border: Border {
                        color: rim,
                        // (no rim under glass: its anti-aliased edge would show as a ring round
                        // the glass; AC-GS-6. Flat, the rim is the surface's edge)
                        // ponytail: where the glass is then not drawn (a video before its first
                        // frame: `Pipeline::begin` fails in `prepare`) the surface shows its fill
                        // without the 1 px rim for those frames; draw the rim from `prepare`'s
                        // outcome if the owner notices.
                        width: if !rim_on || (sure && !KEEP_RIM.load(Relaxed)) {
                            0.0
                        } else {
                            1.0
                        },
                        radius: r.into(),
                    },
                    ..Quad::default()
                },
                fill,
            );
        }
        let draw = |r: &mut iced::Renderer| {
            content
                .as_widget()
                .draw(tree, r, theme, style, layout, cursor, viewport)
        };
        let dark = !themes::current().light;
        match glass::draw(renderer, theme, style, b, r, dark, rim_on) {
            // its content in a layer after the glass (iced draws a layer's quads before its
            // primitives: a button's hover wash would land under the glass)
            true => renderer.with_layer(*viewport, draw),
            false => draw(renderer),
        }
    }
}

/// A chrome bar (`HEIGHT` tall, a capsule): `groups` of 34 px buttons side by side in reading
/// order (mirrored in RTL), parted by [`divider`]s, on ONE surface.
pub fn bar<'a, M: 'a>(groups: Vec<Vec<Element<'a, M>>>) -> Element<'a, M> {
    let mut items: Vec<Element<'a, M>> = Vec::new();
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            items.push(divider());
        }
        items.push(
            dir::row(group)
                .spacing(len(widget_e::SEGMENT_GAP))
                .align_y(Center)
                .into(),
        );
    }
    surface(
        container(dir::row(items).align_y(Center))
            .height(len(k::HEIGHT))
            .center_y(len(k::HEIGHT))
            .padding([0.0, len(k::PAD)]),
    )
}

/// A tray (the Viewer's toolbar, AC-UXF-9): ONE rimless surface holding each non-empty group of
/// `groups` as its own capsule, `TRAY_GAP` apart (a group with no buttons is not drawn). The
/// groups' order mirrors in RTL.
pub fn tray<'a, M: 'a>(groups: Vec<Vec<Element<'a, M>>>) -> Element<'a, M> {
    let pills: Vec<Element<'a, M>> = groups
        .into_iter()
        .filter(|g| !g.is_empty())
        .map(|group| {
            wrap::wrap(
                container(
                    dir::row(group)
                        .spacing(len(widget_e::SEGMENT_GAP))
                        .align_y(Center),
                )
                .padding([len(widget_e::SEGMENT_PAD_Y), len(widget_e::SEGMENT_PAD_X)]),
                Capsule,
            )
        })
        .collect();
    wrap::wrap(
        container(
            dir::row(pills)
                .spacing(len(widget_e::TRAY_GAP))
                .align_y(Center),
        )
        .padding(len(widget_e::TRAY_PAD_Y)),
        Surface {
            skin: Skin::Tray,
            radius: None,
            rim: false,
        },
    )
}

/// A bar of `content` (a title, a figure): `HEIGHT` tall, `TEXT_PAD` from its ends.
pub fn text_bar<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    surface(
        container(content)
            .height(len(k::HEIGHT))
            .center_y(len(k::HEIGHT))
            .padding([0.0, len(k::TEXT_PAD)]),
    )
}

/// The divider between a bar's groups: a 1 px line `DIVIDER_H` tall, `DIVIDER_GAP` either side.
pub fn divider<'a, M: 'a>() -> Element<'a, M> {
    container(
        container(Space::new().width(1.0).height(len(k::DIVIDER_H))).style(|_| {
            container::Style::default()
                .background(face().2)
                .border(Border::default().rounded(0.5))
        }),
    )
    .padding([0.0, len(k::DIVIDER_GAP)])
    .into()
}

/// A chrome panel (the controls card, the info panel over the photo): `content` `PANEL_PAD` in
/// from the surface's edge, the standard corner. It is as wide and tall as `content` asks
/// (give `content` `Fill` to stretch it).
pub fn panel<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    surface(container(content).padding(len(k::PANEL_PAD)))
}

/// A menu over media (the Viewer's zoom menu, the Player's menus): `items` (the option list's
/// floating rows) `width` wide on a chrome panel.
pub fn menu<'a, M: 'a>(width: f32, items: Vec<Element<'a, M>>) -> Element<'a, M> {
    // (OLED: a menu is plain #000000 over media too, never glass; AC-OLED-4)
    if themes::oled() {
        return flat_menu(width, None, items);
    }
    surface(
        container(column(items))
            .padding(len(widget_e::MENU_PAD))
            .width(len(width)),
    )
}

/// A menu on the option list's own card (`dropdown`), the frosted glass where there is a snapshot
/// of the window under it: the app's menus ([`super::context_menu::Face::Flat`]), and OLED's menus
/// over media. Scrolls past `max_height` (the whole menu's height) when it is given.
pub(crate) fn flat_menu<'a, M: 'a>(
    width: f32,
    max_height: Option<f32>,
    items: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    super::glass::frosted(
        half(super::tokens::radius::DROPDOWN),
        match max_height {
            Some(max) => super::option_list::floating_menu_scrolling(width, max, items),
            None => super::option_list::floating_menu_width(width, items),
        },
    )
}

/// [`menu`] that scrolls once its rows pass `max_height` (the whole menu's height).
pub fn menu_scrolling<'a, M: 'a>(
    width: f32,
    max_height: f32,
    items: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    if themes::oled() {
        return flat_menu(width, Some(max_height), items);
    }
    let pad = len(widget_e::MENU_PAD);
    let rows = super::scroll::scroll(column(items));
    surface(
        container(
            container(rows).max_height((max_height - 2.0 * pad).max(len(widget_e::MENU_ITEM_H))),
        )
        .padding(pad)
        .width(len(width)),
    )
}

/// A chrome layer filling the window: `content` at the window's `align` corner, `EDGE` in.
pub fn placed<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    x: iced::alignment::Horizontal,
    y: iced::alignment::Vertical,
) -> Element<'a, M> {
    container(content)
        .padding(len(super::tokens::viewer::EDGE))
        .width(Fill)
        .height(Fill)
        .align_x(x)
        .align_y(y)
        .into()
}

#[cfg(test)]
mod ac_uxf_10 {
    use super::*;
    use crate::testing::shot;
    use crate::themes::{self, DAYLIGHT, SAPPHIRE};

    /// AC-UXF-10: a menu has no outer rim in a light and a dark theme (its outermost pixel row
    /// is the face, as the row just inside it).
    #[test]
    fn ac_uxf_10_a_menu_has_no_outer_rim() {
        for t in [&DAYLIGHT, &SAPPHIRE] {
            themes::set(t);
            let (w, h) = (120usize, 80usize);
            let v: Element<'_, ()> = menu(
                w as f32,
                vec![iced::widget::Space::new().width(10).height(60).into()],
            );
            let px = shot::render(v, w as u32, h as u32);
            let at = |x: usize, y: usize| px[(y * w + x) * 4..(y * w + x) * 4 + 3].to_vec();
            assert_eq!(at(w / 2, 0), at(w / 2, 3), "{}: top rim", t.id);
            assert_eq!(at(0, 30), at(3, 30), "{}: side rim", t.id);
        }
        themes::set(&SAPPHIRE);
    }

    fn at(px: &[u8], w: usize, x: usize, y: usize) -> [u8; 3] {
        let i = (y * w + x) * 4;
        [px[i], px[i + 1], px[i + 2]]
    }

    fn rgb(c: iced::Color) -> [u8; 3] {
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
    }

    /// AC-UXF-9 (review): flat, the viewer's tray is the theme's `track` and its capsules lighter
    /// than it (a dark theme: `widget` a step up; a light one: white), as in
    /// `design/screens/viewer-toolbar`; the round edge button is the theme's `widget`.
    #[test]
    fn ac_uxf_9_the_tray_and_edge_buttons_take_the_designs_tones() {
        for t in [&DAYLIGHT, &SAPPHIRE] {
            themes::set(t);
            let c = themes::c();
            let (w, h) = (160usize, 60usize);
            let v: Element<'_, ()> = tray(vec![vec![
                iced::widget::Space::new().width(60).height(34).into(),
            ]]);
            let px = shot::render(v, w as u32, h as u32);
            // (the tray sits at the top left, 54 tall: 6 px of padding round a 70 px capsule)
            let tray_px = at(&px, w, 3, 27);
            let capsule = at(&px, w, 40, 27);
            assert_eq!(tray_px, rgb(c.track), "{}: tray", t.id);
            let want = match t.light {
                true => rgb(c.widget),
                false => rgb(iced::Color::from_rgb(
                    c.widget.r + (1.0 - c.widget.r) * m::CHROME_CAPSULE_LIFT,
                    c.widget.g + (1.0 - c.widget.g) * m::CHROME_CAPSULE_LIFT,
                    c.widget.b + (1.0 - c.widget.b) * m::CHROME_CAPSULE_LIFT,
                )),
            };
            assert_eq!(capsule, want, "{}: capsule", t.id);
            assert_ne!(
                capsule, tray_px,
                "{}: the capsule parts from the tray",
                t.id
            );
            let round: Element<'_, ()> =
                round_solid(iced::widget::Space::new().width(44).height(44));
            let px = shot::render(round, 44, 44);
            assert_eq!(at(&px, 44, 22, 22), rgb(c.widget), "{}: edge button", t.id);
        }
        themes::set(&SAPPHIRE);
    }
}
