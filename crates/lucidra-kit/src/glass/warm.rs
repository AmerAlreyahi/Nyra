// SPDX-License-Identifier: GPL-3.0-or-later
//! Makes the glass pipeline while nobody waits (docs/specs/first-open.md, AC-FO-2). The pipeline
//! is made on the first glass primitive iced hands the GPU; without this that is the frame in
//! which the first photo appears, and compiling its shaders there is a visible stall. `warm`
//! draws one empty primitive (nothing on screen: `prepare` skips epoch 0) so the app can pay the
//! compile in an idle frame after the library is up.
use iced::widget::Shader;
use iced::widget::shader::Program;
use iced::{Element, Length, Rectangle, mouse};

use super::gpu::Primitive;

struct Warm;

impl<M> Program<M> for Warm {
    type State = ();
    type Primitive = Primitive;

    fn draw(&self, _: &(), _: mouse::Cursor, bounds: Rectangle) -> Primitive {
        Primitive::empty(bounds)
    }
}

/// A 1 px widget that draws nothing but makes the glass pipeline in the frame it is drawn in
/// (once made, drawing it again costs a skipped `prepare`). Show it for a frame or two, then
/// drop it.
pub fn warm<'a, M: 'a>() -> Element<'a, M> {
    Shader::new(Warm)
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(1.0))
        .into()
}
