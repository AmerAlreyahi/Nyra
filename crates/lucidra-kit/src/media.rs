// SPDX-License-Identifier: GPL-3.0-or-later
//! Media surfaces (`docs/design/README.md` §9): the stage under a photo or a video, the
//! top and bottom scrims, the floating card's edge over media, the selection ring of a tile,
//! the `GLASS` pill that carries text over media, the 44 px primary media button, and the
//! Player's always-dark chrome (§9.4). Tokens: `tokens::media`.
//!
//! **No group fade.** iced 0.14 has no subtree opacity (spec §4.7 asks for
//! `fade::scoped(alpha, ..)`). Until the kit's style closures learn a fade factor, chrome is
//! drawn either fully shown or hidden: static design renders show both states, never a
//! half-faded one.
use std::f32::consts::PI;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::Operation;
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Overlay, Shell, overlay, renderer};
use iced::widget::canvas::{self, Frame, Geometry};
use iced::widget::{Space, button, container, stack};
use iced::{Background, Border, Color, Element, Fill, Point, Rectangle, Size, gradient, mouse};

use super::icon::{self, Icon};
use super::scale::{half, len};
use super::themes::{self, Theme, c};
use super::tokens::media as m;
use super::tokens::radius;
use super::wrap;

/// What lies under the media where it does not fill the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    /// The Viewer's default: the theme's canvas (Daylight `#eceff5`, Sapphire `#08101f`).
    #[default]
    Theme,
    /// Black (the Viewer option, and the Player in both themes).
    Black,
    /// Mid grey (a Viewer option).
    Grey,
    /// The transparency checker (`CHECKER`, 16 px squares).
    Checker,
    /// The Player's letterbox: black in both themes (`STAGE_VIDEO`).
    Video,
}

/// `stage`'s fill (the checker's light square for `Checker`).
pub fn stage_colour(stage: Stage) -> Color {
    // (in a fade scope the stage fades too: the song stage folding away shows what is under it,
    // instead of an opaque stage with fading content. The Checker canvas and the video Surface do
    // not fade: no page with them is ever in a fade scope, as the HERO grow is opaque)
    super::fade::apply(match stage {
        Stage::Theme => themes::canvas(),
        Stage::Black => m::STAGE_BLACK,
        Stage::Grey => m::STAGE_GREY,
        Stage::Checker => m::CHECKER.0,
        Stage::Video => m::STAGE_VIDEO,
    })
}

/// `content` centred on a full-window `stage`.
pub fn stage<'a, M: 'a>(stage: Stage, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let body = container(content).center(Fill);
    match stage {
        Stage::Checker => stack![checker(), body].into(),
        _ => {
            let fill = stage_colour(stage);
            body.style(move |_| container::Style::default().background(fill))
                .into()
        }
    }
}

/// A photo or video frame filling its space, cropped to it (`ContentFit::Cover` draws past the
/// widget's bounds: see `clip`).
pub fn cover<'a, M: 'a>(handle: iced::widget::image::Handle) -> Element<'a, M> {
    cover_round(handle, 0.0)
}

/// [`cover`] with corners of `radius`.
pub fn cover_round<'a, M: 'a>(handle: iced::widget::image::Handle, radius: f32) -> Element<'a, M> {
    clip(
        super::fade::picture(handle)
            .border_radius(radius)
            .width(Fill)
            .height(Fill)
            .content_fit(iced::ContentFit::Cover),
    )
}

/// `content` drawn in a layer of its own bounds: nothing it draws shows outside them.
/// `container::clip(true)` only narrows the viewport, which iced 0.14's image widget ignores
/// (a `Cover` image spills over its neighbours on tiny-skia); a layer clips everything.
pub fn clip<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(content, Clip)
}

struct Clip;

thread_local! {
    /// The hover zoom of the `Reactive` whose content is being drawn (1 = none).
    static ZOOM: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// `draw` with every [`picture`] in it zoomed by `zoom` inside its own frame (`Reactive`).
pub(crate) fn zoomed<T>(zoom: f32, draw: impl FnOnce() -> T) -> T {
    struct Restore(f32);
    impl Drop for Restore {
        fn drop(&mut self) {
            ZOOM.set(self.0);
        }
    }
    let _restore = Restore(ZOOM.replace(zoom));
    draw()
}

/// The picture of a media tile: `iced::widget::image`, plus the hover zoom. The picture grows
/// inside a still frame, so its corners stay as round as at rest (the GPU rounds the frame, not
/// the picture: `draw_image`'s clip bounds). Every tile with `Look::MEDIA` draws with this.
pub fn picture(handle: iced::widget::image::Handle) -> Picture {
    Picture {
        handle,
        width: iced::Length::Shrink,
        height: iced::Length::Shrink,
        radius: 0.0,
        fit: iced::ContentFit::Contain,
        opacity: 1.0,
    }
}

/// See [`picture`].
pub struct Picture {
    handle: iced::widget::image::Handle,
    width: iced::Length,
    height: iced::Length,
    radius: f32,
    fit: iced::ContentFit,
    opacity: f32,
}

impl Picture {
    pub fn width(mut self, width: impl Into<iced::Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<iced::Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn border_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn content_fit(mut self, fit: iced::ContentFit) -> Self {
        self.fit = fit;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for Picture {
    fn size(&self) -> Size<iced::Length> {
        Size::new(self.width, self.height)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        iced::widget::image::layout(
            renderer,
            limits,
            &self.handle,
            self.width,
            self.height,
            None,
            self.fit,
            iced::Rotation::default(),
            false,
        )
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let zoom = ZOOM.get();
        let draw = |r: &mut iced::Renderer| {
            iced::widget::image::draw(
                r,
                layout,
                &self.handle,
                None,
                self.radius.into(),
                self.fit,
                iced::widget::image::FilterMethod::default(),
                iced::Rotation::default(),
                self.opacity,
                zoom,
            )
        };
        // (the CPU renderer ignores an image's own clip: a zoom posed there, in a golden, needs
        // a layer of the frame to stay inside it)
        match renderer {
            iced::Renderer::Secondary(_) if zoom != 1.0 => {
                use iced::advanced::Renderer as _;
                if let Some(frame) = layout.bounds().intersection(viewport) {
                    renderer.with_layer(frame, draw);
                }
            }
            _ => draw(renderer),
        }
    }
}

impl<'a, M: 'a> From<Picture> for Element<'a, M> {
    fn from(p: Picture) -> Self {
        Element::new(p)
    }
}

impl<M> wrap::Hook<M> for Clip {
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
        let Some(bounds) = layout.bounds().intersection(viewport) else {
            return;
        };
        renderer.with_layer(bounds, |r| {
            (content.as_widget()).draw(tree, r, theme, style, layout, cursor, &bounds)
        });
    }
}

/// A photo fitted whole inside its space (`ContentFit::Contain`), the stage showing around it.
pub fn contain<'a, M: 'a>(handle: iced::widget::image::Handle) -> Element<'a, M> {
    contain_round(handle, 0.0)
}

/// [`contain`] with corners of `radius` (the film in the floating player's card).
pub fn contain_round<'a, M: 'a>(
    handle: iced::widget::image::Handle,
    radius: f32,
) -> Element<'a, M> {
    super::fade::picture(handle)
        .border_radius(radius)
        .width(Fill)
        .height(Fill)
        .content_fit(iced::ContentFit::Contain)
        .into()
}

/// The transparency checkerboard (16 px squares), filling its space.
pub fn checker<'a, M: 'a>() -> Element<'a, M> {
    canvas::Canvas::new(Checker).width(Fill).height(Fill).into()
}

struct Checker;

impl<M> canvas::Program<M> for Checker {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (light, dark) = m::CHECKER;
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), light);
        let side = len(m::CHECKER_SQUARE);
        let (cols, rows) = (
            (bounds.width / side).ceil() as usize,
            (bounds.height / side).ceil() as usize,
        );
        for y in 0..rows {
            for x in (y % 2..cols).step_by(2) {
                let at = Point::new(x as f32 * side, y as f32 * side);
                frame.fill_rectangle(at, Size::new(side, side), dark);
            }
        }
        vec![frame.into_geometry()]
    }
}

/// A vertical band from `top` to `bottom` (iced's angle π runs top -> bottom).
fn band<'a, M: 'a>(top: Color, bottom: Color, height: f32) -> Element<'a, M> {
    band_in(top, bottom, height, iced::border::Radius::default())
}

/// `band` with rounded corners (a scrim inside a rounded window: the mini player).
fn band_in<'a, M: 'a>(
    top: Color,
    bottom: Color,
    height: f32,
    corners: iced::border::Radius,
) -> Element<'a, M> {
    container(Space::new())
        .width(Fill)
        .height(len(height))
        .style(move |_| {
            // (at a `fade` scope's opacity while the chrome fades)
            let fill = gradient::Linear::new(PI)
                .add_stop(0.0, super::fade::apply(top))
                .add_stop(1.0, super::fade::apply(bottom));
            container::Style::default()
                .background(Background::Gradient(fill.into()))
                .border(Border::default().rounded(corners))
        })
        .into()
}

/// A scrim of `height` at the top (`top`) or bottom edge of a window with `radius` corners
/// (the mini player: the full-size scrims are taller than its window). Same strengths as
/// `SCRIM_TOP` / `SCRIM_BOTTOM`.
pub fn scrim_edge<'a, M: 'a>(top: bool, height: f32, radius: f32) -> Element<'a, M> {
    let r = half(radius);
    match top {
        true => band_in(
            m::SCRIM.scale_alpha(m::SCRIM_TOP_ALPHA),
            Color::TRANSPARENT,
            height,
            iced::border::Radius::default().top(r),
        ),
        false => band_in(
            Color::TRANSPARENT,
            m::SCRIM.scale_alpha(m::SCRIM_BOTTOM_ALPHA),
            height,
            iced::border::Radius::default().bottom(r),
        ),
    }
}

/// `SCRIM_TOP`: 40 % black at the top edge to clear at 112 px. It quiets the media under the
/// top bar; it never carries text alone (§9.3: text sits on a `glass_pill`).
pub fn scrim_top<'a, M: 'a>() -> Element<'a, M> {
    band(
        m::SCRIM.scale_alpha(m::SCRIM_TOP_ALPHA),
        Color::TRANSPARENT,
        m::SCRIM_TOP_H,
    )
}

/// `SCRIM_BOTTOM`: clear to 45 % black at the bottom edge, 176 px tall, behind the floating
/// toolbar or controls. A full-width gradient band, not a shadow.
pub fn scrim_bottom<'a, M: 'a>() -> Element<'a, M> {
    band(
        Color::TRANSPARENT,
        m::SCRIM.scale_alpha(m::SCRIM_BOTTOM_ALPHA),
        m::SCRIM_BOTTOM_H,
    )
}

/// `media` with the scrims laid over it (top, bottom, or both: shown with the chrome).
pub fn scrims<'a, M: 'a>(
    media: impl Into<Element<'a, M>>,
    top: bool,
    bottom: bool,
) -> Element<'a, M> {
    let mut layers = stack![media.into()];
    if top {
        layers = layers.push(container(scrim_top()).align_top(Fill));
    }
    if bottom {
        layers = layers.push(container(scrim_bottom()).align_bottom(Fill));
    }
    layers.into()
}

/// A floating card's 1 px edge over media: a dark hairline on light themes
/// (`divider` vanishes against a white photo), the theme's `rim` on dark ones.
pub fn card_edge() -> Color {
    match themes::current().light {
        true => super::fade::apply(m::CARD_EDGE_LIGHT),
        false => c().rim,
    }
}

/// A floating card over media (level 2, §4.6): opaque `widget`, a `card_edge`, radius 18.
pub fn card<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> container::Container<'a, M> {
    container(content).style(|_| container::Style {
        background: Some(c().widget.into()),
        border: Border {
            color: iced::Color::TRANSPARENT,
            width: 0.0,
            radius: half(m::CARD_RADIUS).into(),
        },
        ..container::Style::default()
    })
}

/// `content` (a tile of radius `TILE_RADIUS`) in `SELECT_RING`: a 2 px `accent` ring outside a
/// 2 px `widget` gap (§8.2). Takes 4 px more on each side than `content`.
pub fn select_ring<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let r = m::TILE_RADIUS;
    let gap = container(content)
        .padding(len(m::SELECT_GAP))
        .style(move |_| {
            container::Style::default().border(Border {
                color: c().widget,
                width: len(m::SELECT_GAP),
                radius: half(r + m::SELECT_GAP).into(),
            })
        });
    container(gap)
        .padding(len(m::SELECT_RING))
        .style(move |_| {
            container::Style::default().border(Border {
                color: c().accent,
                width: len(m::SELECT_RING),
                radius: half(r + m::SELECT_GAP + m::SELECT_RING).into(),
            })
        })
        .into()
}

/// The `GLASS` pill that carries text over media (the title `IMG_2041.HEIC 3 / 128`, badges):
/// white text reads ≥ 8:1 on it over any photo (§9.3). `content`'s text should be
/// `tokens::media::ON_GLASS`.
pub fn glass_pill<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let [y, x] = m::GLASS_PAD;
    container(content)
        .padding([len(y), len(x)])
        .style(|_| {
            container::Style::default()
                .background(super::fade::apply(super::themes::glass()))
                .border(Border::default().rounded(half(radius::CARD)))
                .color(super::fade::apply(m::ON_GLASS))
        })
        .into()
}

/// The round primary media button (`CONTROL_PRIMARY` 44, a 20 px glyph): play / pause in the
/// Player, on an `accent` fill. No `on_press`: dimmed.
pub fn primary_button<'a, M: Clone + 'a>(glyph: Icon, on_press: Option<M>) -> Element<'a, M> {
    primary_button_sized(glyph, m::CONTROL_PRIMARY, m::ICON_PRIMARY, on_press)
}

/// `primary_button` at another size: `side` round with a `glyph_px` glyph (the audio mini
/// player's 34 px play, where 44 does not fit its rows).
pub fn primary_button_sized<'a, M: Clone + 'a>(
    glyph: Icon,
    side: f32,
    glyph_px: f32,
    on_press: Option<M>,
) -> Element<'a, M> {
    let side = len(side);
    let live = on_press.is_some();
    let on = themes::on(c().accent);
    let face = container(icon::icon(glyph, glyph_px).color(on))
        .center(Fill)
        .width(side)
        .height(side);
    let b = button(face).padding(0).style(move |_, status| {
        let fill = match (live, status) {
            (false, _) => c().accent.scale_alpha(0.45),
            (true, button::Status::Hovered | button::Status::Pressed) => {
                c().accent.scale_alpha(0.88)
            }
            (true, _) => c().accent,
        };
        button::Style {
            background: Some(fill.into()),
            text_color: on,
            border: Border::default().rounded(side / 2.0),
            ..button::Style::default()
        }
    });
    super::focus::press(b, side / 2.0, on_press)
        .on_fill(c().accent)
        .into()
}

/// The Player's chrome in Sapphire whatever the app theme (`CHROME_DARK`, §9.4): see `themed`.
/// The dark theme is the app's (`set_chrome`: Sapphire with the app's accent), else the kit's.
pub fn chrome_dark<'a, M: 'a>(build: impl FnOnce() -> Element<'a, M>) -> Element<'a, M> {
    themed(chrome(), build)
}

thread_local! {
    /// The theme of the always-dark Player chrome, as the app set it (`set_chrome`).
    // (per thread like `themes::set`: the UI thread builds and draws; parallel tests stay apart)
    static CHROME: std::cell::Cell<Option<&'static Theme>> = const { std::cell::Cell::new(None) };
}

/// Sets the dark theme the Player chrome is drawn in: the app's (`State::chrome_theme`: OLED in
/// the OLED mode, else the dark pick, so a light window's Player keeps the dark theme chosen).
pub fn set_chrome(theme: &'static Theme) {
    CHROME.with(|t| t.set(Some(theme)));
}

/// The Player chrome's theme: `set_chrome`'s, else `SAPPHIRE`.
pub fn chrome() -> &'static Theme {
    CHROME.with(|t| t.get()).unwrap_or(&themes::SAPPHIRE)
}

/// `build`'s view built AND laid out, updated and drawn in `theme` (kit parts read the theme
/// both while they are built and in their style closures at draw time), then the theme in use
/// is back for the rest of the window.
pub fn themed<'a, M: 'a>(
    theme: &'static Theme,
    build: impl FnOnce() -> Element<'a, M>,
) -> Element<'a, M> {
    let content = in_theme(theme, build);
    wrap::wrap(content, Themed(theme))
}

fn in_theme<T>(theme: &'static Theme, f: impl FnOnce() -> T) -> T {
    struct Restore(&'static Theme);
    impl Drop for Restore {
        fn drop(&mut self) {
            themes::set(self.0);
        }
    }
    let _restore = Restore(themes::base());
    themes::set(theme);
    f()
}

struct Themed(&'static Theme);

impl<M> wrap::Hook<M> for Themed {
    fn layout(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        in_theme(self.0, || {
            content.as_widget_mut().layout(tree, renderer, limits)
        })
    }

    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        in_theme(self.0, || {
            content.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            )
        });
    }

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
        in_theme(self.0, || {
            (content.as_widget()).draw(tree, renderer, theme, style, layout, cursor, viewport)
        });
    }

    fn overlay<'b>(
        &self,
        overlay: overlay::Element<'b, M, iced::Theme, iced::Renderer>,
    ) -> overlay::Element<'b, M, iced::Theme, iced::Renderer>
    where
        M: 'b,
    {
        overlay::Element::new(Box::new(ThemedOverlay(self.0, overlay)))
    }
}

/// An overlay (a menu, a tooltip) drawn in its widget's theme.
struct ThemedOverlay<'b, M>(
    &'static Theme,
    overlay::Element<'b, M, iced::Theme, iced::Renderer>,
);

impl<'b, M: 'b> Overlay<M, iced::Theme, iced::Renderer> for ThemedOverlay<'b, M> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        in_theme(self.0, || self.1.as_overlay_mut().layout(renderer, bounds))
    }
    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        in_theme(self.0, || {
            self.1
                .as_overlay()
                .draw(renderer, theme, style, layout, cursor)
        });
    }
    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.1.as_overlay_mut().operate(layout, renderer, operation);
    }
    fn update(
        &mut self,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        in_theme(self.0, || {
            self.1
                .as_overlay_mut()
                .update(event, layout, cursor, renderer, clipboard, shell)
        });
    }
    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.1
            .as_overlay()
            .mouse_interaction(layout, cursor, renderer)
    }
    fn overlay<'a>(
        &'a mut self,
        layout: Layout<'a>,
        renderer: &iced::Renderer,
    ) -> Option<overlay::Element<'a, M, iced::Theme, iced::Renderer>> {
        let theme = self.0;
        let nested = self.1.as_overlay_mut().overlay(layout, renderer)?;
        Some(overlay::Element::new(Box::new(ThemedOverlay(
            theme, nested,
        ))))
    }
    fn index(&self) -> f32 {
        self.1.as_overlay().index()
    }
}
