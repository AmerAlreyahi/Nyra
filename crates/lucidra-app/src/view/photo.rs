// SPDX-License-Identifier: GPL-3.0-or-later
//! The Viewer's stage widget (ADR 0011 §5): one texture drawn at the zoom, pan and quarter
//! turns of `viewer::zoom::View`, clipped to the stage. Zooming and panning move the texture;
//! nothing re-lays out. It also turns the pointer into the Viewer's messages: the wheel zooms
//! about the pointer, a drag pans, a double-click toggles fit / 100 %, and it reports the stage's
//! size when it changes (the decode size and the zoom maths follow it).
use std::f32::consts::FRAC_PI_2;
use std::time::{Duration, Instant};

use iced::advanced::image::{FilterMethod, Handle, Image, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, renderer};
use iced::{Element, Event, Length, Point, Radians, Rectangle, Size, Vector, mouse};

use crate::app::Message;
use crate::viewer::{Ghost, Msg, Slot, Viewer, zoom};

type R = iced::Renderer;
type T = iced::Theme;

/// Two presses closer than this (and `SLOP` px) are a double-click.
const DOUBLE: Duration = lucidra_kit::motion::DOUBLE_CLICK;
const SLOP: f32 = 4.0;
/// One wheel notch in pixel deltas (trackpads send pixels).
const NOTCH_PX: f32 = 50.0;

/// What the stage draws: the texture of the best level, the image's full (shown) size, the view,
/// the quarter turns, the display's scale factor.
pub struct Photo {
    pub handle: Option<Handle>,
    /// The image as shown upright (header size), before the view's quarter turns.
    pub image: Size,
    pub view: zoom::View,
    pub turns: u8,
    /// Quarter turns still to go while a turn glides (0 at rest, AC-ML-5).
    pub spin: f32,
    pub scale: f32,
    /// Draw nearest-neighbour (real pixels at high zoom).
    pub sharp: bool,
    /// Hide the pointer (the chrome is hidden).
    pub hide_pointer: bool,
    /// The level's small copy for the chrome's glass, and the stage's colour round the photo.
    pub backdrop: Option<Handle>,
    pub stage: iced::Color,
    /// Drawn `dx` px to the side at this opacity while a step slides (AC-ML-5); 0 and 1 at rest.
    pub dx: f32,
    pub opacity: f32,
    /// Takes the pointer and reports the stage's size (the leaving photo only draws).
    pub live: bool,
}

#[derive(Debug, Default)]
struct State {
    /// The stage's size as last reported.
    reported: Option<Size>,
    press: Option<(Instant, Point)>,
    drag: Option<Point>,
    /// The press on a photo larger than the stage has not moved yet: let go, it is a click.
    still: bool,
}

impl Photo {
    /// A stage with no texture yet (it still reports its size and takes the pointer).
    pub fn empty() -> Photo {
        Photo {
            handle: None,
            image: Size::new(1.0, 1.0),
            view: zoom::View::default(),
            turns: 0,
            spin: 0.0,
            scale: 1.0,
            sharp: false,
            hide_pointer: false,
            backdrop: None,
            stage: iced::Color::TRANSPARENT,
            dx: 0.0,
            opacity: 1.0,
            live: true,
        }
    }

    /// A non-interactive photo drawn from a frozen [`Ghost`] (slide-out or slideshow crossfade).
    pub fn from_ghost(g: &Ghost, scale: f32, stage: iced::Color, dx: f32, opacity: f32) -> Photo {
        Photo {
            handle: Some(g.handle.clone()),
            image: g.image,
            view: g.view,
            turns: g.turns,
            scale,
            stage,
            dx,
            opacity,
            live: false,
            ..Photo::empty()
        }
    }

    /// A live photo drawn from the Viewer's current [`Slot`] (shared by the Viewer and slideshow).
    pub fn from_slot(
        vw: &Viewer,
        slot: &Slot,
        stage: iced::Color,
        hide_pointer: bool,
    ) -> Option<Photo> {
        let level = slot.level.as_ref()?;
        // Draw the active animation frame through this same Photo widget (AC-AN-2, AC-AN-3);
        // slideshows always show the first frame from `level` (AC-AN-5).
        let handle = match vw.slideshow.active {
            true => level.handle.clone(),
            false => vw
                .anim
                .current_handle_for(vw.current())
                .cloned()
                .unwrap_or_else(|| level.handle.clone()),
        };
        Some(Photo {
            handle: Some(handle),
            image: slot.image_size()?,
            view: vw.shown_view(),
            turns: vw.turn().quarters,
            spin: 0.0,
            scale: vw.scale,
            sharp: false,
            hide_pointer,
            backdrop: slot.backdrop().cloned(),
            stage,
            dx: 0.0,
            opacity: 1.0,
            live: true,
        })
    }

    /// The image as the view turns it (a quarter turn swaps its sides).
    fn turned(&self) -> Size {
        match self.turns % 2 {
            1 => Size::new(self.image.height, self.image.width),
            _ => self.image,
        }
    }

    fn pannable(&self, stage: Size) -> bool {
        self.view.overflows(self.turned(), stage, self.scale)
    }

    /// Opacity passed to the renderer: multiplies `self.opacity` by the active `fade::fade`
    /// scope's alpha so `Crossfade::view` can crossfade `Photo` in place during a slideshow
    /// without an extra layer. Outside a fade scope `fade::alpha()` is `1.0`, leaving all other
    /// callers unchanged.
    fn effective_opacity(&self) -> f32 {
        self.opacity * lucidra_kit::fade::alpha()
    }
}

impl Widget<Message, T, R> for Photo {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _: &Tree,
        r: &mut R,
        _: &T,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let Some(handle) = &self.handle else {
            return;
        };
        iced_winit::reveal::ready();
        if self.live && crate::trace::on() {
            crate::trace::drawn(handle.id(), "the photo");
        }
        let b = layout.bounds();
        let shown = self.view.rect(self.turned(), b.size(), self.scale);
        // iced turns an image about its bounds' centre: give it the unturned rectangle there
        let (w, h) = match self.turns % 2 {
            1 => (shown.height, shown.width),
            _ => (shown.width, shown.height),
        };
        let centre = Point::new(
            b.x + shown.x + shown.width / 2.0,
            b.y + shown.y + shown.height / 2.0,
        );
        let at = Rectangle::new(
            Point::new(centre.x - w / 2.0 + self.dx, centre.y - h / 2.0),
            Size::new(w, h),
        );
        let image = Image {
            handle: handle.clone(),
            filter_method: match self.sharp {
                true => FilterMethod::Nearest,
                false => FilterMethod::Linear,
            },
            rotation: Radians(FRAC_PI_2 * (f32::from(self.turns % 4) + self.spin)),
            border_radius: Default::default(),
            opacity: self.effective_opacity(),
            snap: true,
        };
        r.draw_image(image, at, b);
        // what the chrome's glass frosts: this photo where it is drawn (drawn before the chrome)
        if let Some(copy) = self.backdrop.as_ref().filter(|_| self.live) {
            lucidra_kit::glass::behind(lucidra_kit::glass::Backdrop {
                source: lucidra_kit::glass::Source::Image(copy.clone()),
                at: Rectangle::new(
                    Point::new(b.x + shown.x, b.y + shown.y),
                    Size::new(shown.width, shown.height),
                ),
                turns: self.turns % 4,
                stage: self.stage,
            });
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &R,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        if !self.live {
            return;
        }
        let b = layout.bounds();
        let state = tree.state.downcast_mut::<State>();
        if state.reported != Some(b.size()) {
            state.reported = Some(b.size());
            shell.publish(Message::Viewer(Msg::Viewport(b.size())));
        }
        let at = cursor.position_in(b);
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if let Some(at) = at {
                    let notches = match *delta {
                        mouse::ScrollDelta::Lines { y, .. } => y,
                        mouse::ScrollDelta::Pixels { y, .. } => y / NOTCH_PX,
                    };
                    if notches != 0.0 {
                        shell.publish(Message::Viewer(Msg::Wheel { notches, at }));
                        shell.capture_event();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = at else { return };
                let now = Instant::now();
                let double = state.press.is_some_and(|(t, p)| {
                    now.duration_since(t) <= DOUBLE && p.distance(at) <= SLOP
                });
                let pannable = self.pannable(b.size());
                if double {
                    state.press = None;
                    state.drag = None;
                    state.still = false;
                    // (the first click of the pair toggled the controls: put them back)
                    shell.publish(Message::Viewer(Msg::UndoClick));
                    shell.publish(Message::Viewer(Msg::Toggle(at)));
                } else {
                    state.press = Some((now, at));
                    state.drag = pannable.then_some(at);
                    state.still = pannable;
                    // a click hides / shows the controls (AC-UXF-2); on a photo that can be
                    // dragged it is one only once it is let go in place
                    if !pannable {
                        shell.publish(Message::Viewer(Msg::Click));
                    }
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let (Some(from), Some(p)) = (state.drag, cursor.position_in(b)) {
                    let by = Vector::new(p.x - from.x, p.y - from.y);
                    let far = state.press.is_none_or(|(_, at)| at.distance(p) > SLOP);
                    if (by.x != 0.0 || by.y != 0.0) && (far || !state.still) {
                        state.still = false;
                        state.drag = Some(p);
                        shell.publish(Message::Viewer(Msg::Pan(by)));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.drag = None;
                if std::mem::take(&mut state.still) {
                    shell.publish(Message::Viewer(Msg::Click));
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &R,
    ) -> mouse::Interaction {
        let b = layout.bounds();
        if !self.live || !cursor.is_over(b) {
            return mouse::Interaction::None;
        }
        if self.hide_pointer {
            return mouse::Interaction::Hidden;
        }
        let state = tree.state.downcast_ref::<State>();
        match (state.drag.is_some(), self.pannable(b.size())) {
            (true, _) => lucidra_kit::drag::grabbing(),
            (false, true) => lucidra_kit::drag::grab(),
            (false, false) => mouse::Interaction::None,
        }
    }
}

impl<'a> From<Photo> for Element<'a, Message> {
    fn from(p: Photo) -> Self {
        Element::new(p)
    }
}

#[cfg(test)]
#[path = "photo_tests.rs"]
mod tests;
