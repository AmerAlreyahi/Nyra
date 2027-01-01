// SPDX-License-Identifier: GPL-3.0-or-later
//! Glass over the app's own surfaces (owner 2026-12-12: "try the one-time snapshot"; ADR 0008
//! amendment 2026-12-12, spike `spikes/glass-snapshot/`): a menu over the library grid, the
//! sidebar or Settings frosts what lies behind it, like the chrome over a photo.
//!
//! iced hands no frame back (its window surface is `RENDER_ATTACHMENT` only: a primitive cannot
//! read its target). What it can do is render its own layer stack offscreen
//! (`Headless::screenshot`, iced's path for `window::screenshot`); and while a floating layer
//! draws, that stack holds exactly what lies behind it. So [`snapshot`] (a full-window layer)
//! renders it **once**, at ≤ [`SNAPSHOT_MAX`] px on its long side, the first time it draws, keeps
//! it in its widget state while it stays open (a still backdrop: blurred once, then only the
//! glass quads are drawn) and lets it go when it closes. Cards in it made with [`frosted`] draw
//! glass over it; everywhere else (tiny-skia, Reduce transparency, a device without glass) they
//! draw as they always have.
//!
//! Cost (lavapipe, 1440 × 900, `spikes/glass-snapshot/RESULTS.md`): the capture ~5 ms once per
//! open, 2.5 MB kept while open; then the same per-frame cost as the chrome's glass. Nothing runs
//! while nothing moves.
// ponytail: the capture reads the picture back to the CPU and uploads it again (iced's public
// path, every backend); render the stack straight into a glass texture (`present` into our own
// view, needs the device before the first glass) to save the read-back's GPU wait and 2.5 MB.
// ponytail: while the window is resized under an open menu the card is flat; the snapshot is
// retaken on the first frame drawn at an unchanged size (the next event after the resize ends).
// ponytail: a `snapshot` is not retaken while the layer stays open (a thumbnail arriving under an
// open menu shows from the next open); a layer over a backdrop that keeps moving (the floating
// player over a scrolling grid) is a `live` one: retaken when its stamp changes, at most every
// `RETAKE_GAP` (a capture per frame cost +15 ms/frame on lavapipe).
use std::cell::{Cell, RefCell};
use std::sync::atomic::Ordering;
use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Headless};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay};
use iced::widget::image::Handle;
use iced::{Element, Event, Rectangle, Size, Vector, mouse};

use super::super::{themes, wrap};
use super::{BEHIND, Backdrop, CAPTURING, EPOCH, IN_SCOPE, STATS, Source};

/// The snapshot's long side (px): the glass frosts it by 13 pt at half the window's resolution,
/// as it does a photo's backdrop copy (`BACKDROP_MAX`).
pub const SNAPSHOT_MAX: u32 = super::BACKDROP_MAX;

thread_local! {
    /// A [`frosted`] card is drawing on glass: its frame leaves out its opaque fill.
    static FROSTING: Cell<bool> = const { Cell::new(false) };
}

/// A card is being drawn on glass (the floating menu's frame reads it: no opaque fill then).
pub fn frosting() -> bool {
    FROSTING.get()
}

/// A floating layer over the whole window (a menu's layer): what lies behind it is captured once
/// when it first draws and is the glass's backdrop for its [`frosted`] cards while it is open.
/// Inside a media window (a backdrop is registered already) it captures nothing.
pub fn snapshot<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Snapshot {
        content: content.into(),
        live: None,
    })
}

/// The longest a [`live`] snapshot is kept once what lies behind has changed: it is retaken
/// at most this often (a capture per scroll frame cost +15 ms on lavapipe, ADR 0008), and once
/// more at the end of the burst.
pub use crate::motion::GLASS_RETAKE_GAP as RETAKE_GAP;

/// [`snapshot`] for a layer that is smaller than the window and stays open while the page under
/// it moves (the floating player over the library): `window` is the whole window (what is
/// captured and what the glass frosts: the layer's own bounds are only where it draws), and the
/// picture is retaken when `stamp` changes (the caller's fingerprint of what lies behind: the
/// page, its scroll, its thumbnails, the theme), at most every [`RETAKE_GAP`] and once more when
/// the changes stop. A stamp that stays the same costs nothing: no timer, no capture.
// ponytail: the stamp is the caller's fingerprint, not a diff of the pixels: what it leaves out
// (a tile's hover wash under the glass) shows from the next change. Hash more into it if the
// owner notices.
pub fn live<'a, M: 'a>(
    window: Size,
    region: Rectangle,
    stamp: u64,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    Element::new(Snapshot {
        content: content.into(),
        live: Some(Live {
            window,
            stamp,
            region: Some(region),
        }),
    })
}

/// What a [`live`] snapshot is told.
struct Live {
    window: Size,
    stamp: u64,
    region: Option<Rectangle>,
}

/// `card` (a floating card with corner `radius`) on Liquid Glass when something lies behind it
/// (a media stage, a [`snapshot`]), else as it is.
pub fn frosted<'a, M: 'a>(radius: f32, card: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(
        card,
        Frosted {
            radius,
            face: Face::Plain,
        },
    )
}

/// [`frosted`] with less tint, so that what lies behind shows through (the sort menu, owner
/// 2027-01-01: docs/specs/sorting.md).
pub fn frosted_clear<'a, M: 'a>(radius: f32, card: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(
        card,
        Frosted {
            radius,
            face: Face::Clear,
        },
    )
}

/// [`frosted`] for a small card over a film (the seek preview): clearer still, so that it reads as
/// glass at its size (docs/specs/player-features.md AC-PF-23).
pub fn frosted_preview<'a, M: 'a>(radius: f32, card: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(
        card,
        Frosted {
            radius,
            face: Face::Preview,
        },
    )
}

/// The whole window behind a dialog, frosted (Settings: the focus is on the dialog): glass with
/// no shape and no rim over the open [`snapshot`]'s picture, in OLED too (dark, then dimmed to
/// black by the caller). Nothing where there is no glass (the dim alone, as before).
pub fn veil<'a, M: 'a>() -> Element<'a, M> {
    wrap::wrap(
        iced::widget::Space::new()
            .width(iced::Fill)
            .height(iced::Fill),
        Veil,
    )
}

/// The veil's blur radius (pt): the glass's own frost.
const VEIL_FROST: f32 = 16.0;

struct Veil;

impl<M> wrap::Hook<M> for Veil {
    fn draw(
        &self,
        _: &Element<'_, M>,
        _: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let dark = themes::oled() || !themes::current().light;
        let blur = super::material::Material::blur_only(VEIL_FROST);
        let _ = super::draw_material(renderer, theme, style, layout.bounds(), 0.0, dark, blur);
    }
}

struct Frosted {
    radius: f32,
    face: Face,
}

#[derive(Clone, Copy)]
enum Face {
    Plain,
    Clear,
    Preview,
}

impl<M> wrap::Hook<M> for Frosted {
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
        let draw = |r: &mut iced::Renderer| {
            content
                .as_widget()
                .draw(tree, r, theme, style, layout, cursor, viewport)
        };
        let b = layout.bounds();
        let radius = self.radius.min(b.width.min(b.height) / 2.0);
        let dark = !themes::current().light;
        // (the card leaves out its fill only where the glass is sure to cover it)
        let sure = super::available(renderer);
        // (OLED: a menu is plain black, never glass: AC-OLED-4)
        let accent = themes::c().accent;
        let material = match self.face {
            Face::Plain => super::style().material(accent, dark),
            Face::Clear => super::style().clear_material(accent, dark),
            Face::Preview => super::style().preview_material(accent, dark),
        };
        let glass = |r: &mut iced::Renderer| {
            super::draw_material(r, theme, style, b, radius, dark, material.rimless())
        };
        if themes::oled() || !glass(renderer) {
            return draw(renderer);
        }
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                FROSTING.set(self.0);
            }
        }
        let _restore = Restore(FROSTING.replace(sure));
        // (in a layer after the glass: iced draws a layer's quads before its primitives)
        renderer.with_layer(*viewport, draw);
    }
}

/// The theme in use as set (not a fade scope's copy): one per theme, so its address is its key.
fn look() -> usize {
    std::ptr::from_ref(crate::themes::base()) as usize
}

/// What a snapshot layer keeps while it is open.
struct Taken {
    size: Size,
    picture: Handle,
    /// Where the picture lies in the window (the whole window, or a live snapshot's region).
    area: Rectangle,
    /// A live snapshot's fingerprint of what lay behind, and when it was taken.
    stamp: u64,
    taken_at: Instant,
    /// The theme it was taken in: a new theme or mode retakes it (owner 2026-12-16: the page
    /// behind Settings kept the old theme until Settings was closed).
    look: usize,
}

/// The snapshot kept while open, and the size the layer was last drawn at.
#[derive(Default)]
struct Kept {
    taken: Option<Taken>,
    last: Option<Size>,
    /// A live snapshot drew an older picture because a retake was too soon: it asks for a frame
    /// when the gap has passed.
    late: bool,
}

type State = RefCell<Kept>;

struct Snapshot<'a, M> {
    content: Element<'a, M>,
    live: Option<Live>,
}

impl<M> Snapshot<'_, M> {
    /// What lies behind (captured now, or kept from an earlier frame of this open).
    fn backdrop(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        b: Rectangle,
    ) -> Option<(Handle, Rectangle)> {
        let state = tree.state.downcast_ref::<State>();
        let last = state.borrow_mut().last.replace(b.size());
        let stamp = self.live.as_ref().map(|l| l.stamp);
        let look = look();
        let kept = state.borrow().taken.as_ref().map(|t| {
            (
                t.size,
                (t.picture.clone(), t.area),
                t.stamp,
                t.taken_at,
                t.look,
            )
        });
        match kept {
            Some((size, picture, taken_stamp, at, taken_look))
                if size == b.size() && taken_look == look =>
            {
                // (live: what lay behind changed; retake it unless that was done just now)
                let changed = stamp.is_some_and(|s| s != taken_stamp);
                if !changed {
                    state.borrow_mut().late = false;
                    return Some(picture);
                }
                if at.elapsed() < RETAKE_GAP {
                    state.borrow_mut().late = true;
                    return Some(picture);
                }
            }
            // the window is being resized under an open menu: the flat card until the size
            // holds for two frames (a capture per resize frame cost ~250 ms each on lavapipe)
            Some(_) if last != Some(b.size()) => return None,
            _ => {}
        }
        state.borrow_mut().late = false;
        let k = (SNAPSHOT_MAX as f32 / b.width.max(b.height)).min(1.0);
        let (w, h) = ((b.width * k).round() as u32, (b.height * k).round() as u32);
        if w == 0 || h == 0 || !k.is_finite() {
            return None;
        }
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                CAPTURING.set(false);
            }
        }
        CAPTURING.set(true);
        let done = Done;
        let started = std::time::Instant::now();
        let bytes = renderer.screenshot(Size::new(w, h), k, themes::base().c.bg);
        STATS
            .snapshot_us
            .store(started.elapsed().as_micros() as u64, Ordering::Relaxed);
        drop(done);
        if bytes.len() != (w * h * 4) as usize {
            return None;
        }
        STATS.snapshots.fetch_add(1, Ordering::Relaxed);
        // (live: only the band the glass lies in goes on to the GPU; the blur and the upload
        // cost by its pixels)
        let (picture, area) = match self.live.as_ref().and_then(|l| l.region) {
            Some(region) => {
                let (x0, y0) = (
                    ((region.x * k).floor().max(0.0) as u32).min(w - 1),
                    ((region.y * k).floor().max(0.0) as u32).min(h - 1),
                );
                let (x1, y1) = (
                    ((region.x + region.width) * k)
                        .ceil()
                        .clamp(x0 as f32 + 1.0, w as f32) as u32,
                    ((region.y + region.height) * k)
                        .ceil()
                        .clamp(y0 as f32 + 1.0, h as f32) as u32,
                );
                let mut crop = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 4) as usize);
                for y in y0..y1 {
                    let i = ((y * w + x0) * 4) as usize;
                    crop.extend_from_slice(&bytes[i..i + ((x1 - x0) * 4) as usize]);
                }
                let at = Rectangle::new(
                    iced::Point::new(x0 as f32 / k, y0 as f32 / k),
                    Size::new((x1 - x0) as f32 / k, (y1 - y0) as f32 / k),
                );
                (crate::upload::handle(x1 - x0, y1 - y0, crop), at)
            }
            None => (crate::upload::handle(w, h, bytes), b),
        };
        state.borrow_mut().taken = Some(Taken {
            size: b.size(),
            picture: picture.clone(),
            area,
            stamp: stamp.unwrap_or(0),
            taken_at: Instant::now(),
            look,
        });
        Some((picture, area))
    }
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for Snapshot<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<iced::Length> {
        self.content.as_widget().size()
    }
    fn size_hint(&self) -> Size<iced::Length> {
        self.content.as_widget().size_hint()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        (self.content.as_widget_mut()).layout(&mut tree.children[0], renderer, limits)
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let draw = |r: &mut iced::Renderer| {
            (self.content.as_widget()).draw(
                &tree.children[0],
                r,
                theme,
                style,
                layout,
                cursor,
                viewport,
            )
        };
        // (a device known not to draw glass, or a software adapter: nothing to capture for)
        let wanted = super::enabled()
            && matches!(renderer, iced::Renderer::Primary(_))
            && super::support() != Some(false)
            && !super::software_adapter()
            && super::current().is_none()
            && !CAPTURING.get();
        // (a live snapshot captures and frosts the whole window, whatever its layer's own bounds)
        let b = match &self.live {
            Some(l) => Rectangle::new(iced::Point::ORIGIN, l.window),
            None => layout.bounds(),
        };
        let Some((picture, area)) = wanted.then(|| self.backdrop(tree, renderer, b)).flatten()
        else {
            return draw(renderer);
        };
        // its own frame of glass, as a media window's `scope` opens one
        struct Close(bool);
        impl Drop for Close {
            fn drop(&mut self) {
                BEHIND.with_borrow_mut(|b| *b = None);
                IN_SCOPE.set(self.0);
            }
        }
        EPOCH.fetch_add(1, Ordering::Relaxed);
        let _close = Close(IN_SCOPE.replace(true));
        BEHIND.with_borrow_mut(|behind| {
            *behind = Some(Backdrop {
                source: Source::Image(picture),
                at: area,
                turns: 0,
                stage: themes::base().c.bg,
            })
        });
        draw(renderer);
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        (self.content.as_widget_mut()).operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        // (a live picture that was too young to retake: a frame when it may be, so the end of a
        // burst of changes shows; only while one waits, never at rest)
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            let kept = tree.state.downcast_ref::<State>().borrow();
            if let (true, Some(t)) = (kept.late, &kept.taken) {
                let due = t.taken_at + RETAKE_GAP;
                shell.request_redraw_at(due.max(*now));
            }
        }
        (self.content.as_widget_mut()).update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        (self.content.as_widget()).mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        (self.content.as_widget_mut()).overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
