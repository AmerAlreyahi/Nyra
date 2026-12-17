// SPDX-License-Identifier: GPL-3.0-or-later
//! The crossfade of a new look (AC-TCF-1..5, `docs/specs/theme-crossfade.md`): a picture of the
//! window as it was, drawn over the new UI and faded out. The picture is the last presented frame
//! (`iced::window::screenshot`, asked once per change, in the same turn as the change, so the
//! renderer still holds the old frame); it is held only while it fades.
use std::time::Instant;

use iced::widget::image::Handle;
use iced_runtime::core::Bytes;
use lucidra_kit::motion::{self, Shown};
use lucidra_kit::themes::Theme;

use crate::i18n::Lang;

/// The most bytes of one strip. iced_wgpu uploads a picture of 2 MiB or more on a worker thread
/// and draws frames without it until it lands: the new look would show for a frame or two before
/// the old frame appears (a flash). Smaller pictures are uploaded in the draw that first shows
/// them, so the frame is cut into strips below it.
// ponytail: 2 MiB is iced_wgpu 0.14.0's private MAX_SYNC_SIZE (`src/image/cache.rs:235`); re-check it
// on every iced upgrade (a larger picture there is uploaded on a worker thread and shows late).
// Strips go into iced_wgpu's raster atlas, which never shrinks: the first fade keeps one screen of
// RGBA in VRAM for the session (`docs/perf.md`); a shader primitive with a texture of our own
// would avoid both.
const STRIP_BYTES: usize = 2_000_000;

/// The old frame: horizontal strips of the window's picture (top to bottom) and the scale it was
/// taken at.
#[derive(Debug, Clone)]
pub struct Shot {
    strips: Vec<(Handle, u32)>,
    scale: f32,
    bytes: usize,
}

impl Shot {
    /// `rgba` (`width` x `height` physical pixels, top row first) cut into strips; `scale` is the
    /// window's physical pixels per logical one. A row range of `rgba` is one byte range, so the
    /// strips share the one buffer (no copy).
    pub fn new(width: u32, height: u32, rgba: Bytes, scale: f32) -> Shot {
        let row = (width as usize * 4).max(1);
        let n = (rgba.len() / STRIP_BYTES + 1).min(height.max(1) as usize);
        let rows = height.div_ceil(n as u32).max(1);
        let strips = (0..height)
            .step_by(rows as usize)
            .map(|y| {
                let r = rows.min(height - y);
                let at = y as usize * row;
                let bytes = rgba.slice(at..at + r as usize * row);
                (lucidra_kit::upload::handle(width, r, bytes), r)
            })
            .collect();
        Shot {
            strips,
            scale: scale.max(0.1),
            bytes: rgba.len(),
        }
    }

    /// Each strip's picture and its height in logical pixels.
    pub fn strips(&self) -> impl Iterator<Item = (&Handle, f32)> {
        self.strips
            .iter()
            .map(|(h, rows)| (h, *rows as f32 / self.scale))
    }

    /// No pixels (a window of no area).
    pub fn is_empty(&self) -> bool {
        self.bytes == 0
    }

    /// The bytes held (RGBA).
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

/// What the window is drawn with that a change of look changes: the colours and the language.
#[derive(Clone, Copy)]
pub struct Look {
    pub theme: &'static Theme,
    pub chrome: &'static Theme,
    pub lang: Lang,
}

impl Look {
    /// The same colours and language.
    pub fn same(&self, other: &Look) -> bool {
        std::ptr::eq(self.theme, other.theme)
            && std::ptr::eq(self.chrome, other.chrome)
            && self.lang == other.lang
    }
}

/// The old frame and its fade, and the old look held until the frame is in hand.
///
/// A real window answers a screenshot after the next redraw (iced_winit runs `update` at
/// `AboutToWait` and the answer comes back as a user event), so a change that drew its new look
/// at once would show it for a frame before the old frame came back on top. Instead the window
/// keeps drawing the old look (`held`) from the ask until the picture lands, and switches in the
/// update that receives it (AC-TCF-3).
pub struct LookFade {
    shot: Option<Shot>,
    fade: Shown,
    /// Which ask the next picture answers (a picture of an older ask is dropped).
    ticket: u64,
    /// The open ask: when it was made.
    asked: Option<Instant>,
    /// The look the window is drawn with (what it was before the open ask).
    shown: Option<Look>,
}

impl LookFade {
    pub fn new(now: Instant) -> Self {
        LookFade {
            shot: None,
            fade: Shown::at_rest(motion::CROSSFADE_PACE, false, now),
            ticket: 0,
            asked: None,
            shown: None,
        }
    }

    /// The look the window is drawn with (`None` before the first frame's look is known).
    pub fn shown(&self) -> Option<&Look> {
        self.shown.as_ref()
    }

    /// The look is now `look` (a change committed, or the first look).
    pub fn settle(&mut self, look: Look) {
        self.shown = Some(look);
    }

    /// The old look while a picture is awaited: the window keeps drawing with it.
    pub fn held(&self) -> Option<&Look> {
        self.asked.and(self.shown.as_ref())
    }

    /// The look changed at `now`: the ticket to ask a picture for, or `None` where the change
    /// stays instant (reduced motion, the CPU renderer: no read-back, AC-TCF-5).
    pub fn ask(&mut self, now: Instant) -> Option<u64> {
        if motion::reduced() || lucidra_kit::fade::cpu() {
            self.instant();
            return None;
        }
        self.ticket += 1;
        self.asked = Some(now);
        Some(self.ticket)
    }

    /// The change is instant: no picture, none asked for, one on its way is dropped.
    pub fn instant(&mut self) {
        self.ticket += 1;
        self.asked = None;
        self.shot = None;
    }

    /// A picture is asked for or fades: the look may not be switched with a new capture.
    pub fn busy(&self, now: Instant) -> bool {
        self.asked.is_some() || self.moving(now)
    }

    /// The ask the app waits on (`None`: nothing asked, or answered).
    pub fn pending(&self) -> Option<u64> {
        self.asked.map(|_| self.ticket)
    }

    /// No picture came within `CROSSFADE_LATE`: the ask is dropped (true: the new look is due now).
    pub fn expire(&mut self, now: Instant) -> bool {
        let late = self
            .asked
            .is_some_and(|at| now.saturating_duration_since(at) > motion::CROSSFADE_LATE);
        if late {
            self.instant();
        }
        late
    }

    /// The picture of ask `ticket` arrived at `now`: it starts fading from opaque (it is what the
    /// window showed when asked) unless it is stale, late, empty or motion became reduced
    /// meanwhile. Returns whether the ask was answered (the new look is due now either way).
    pub fn arrive(&mut self, ticket: u64, shot: Shot, now: Instant) -> bool {
        let Some(asked) = self.asked.filter(|_| ticket == self.ticket) else {
            return false;
        };
        self.asked = None;
        if motion::reduced()
            || shot.is_empty()
            || now.saturating_duration_since(asked) > motion::CROSSFADE_LATE
        {
            return true;
        }
        self.shot = Some(shot);
        self.fade = Shown::closing(motion::CROSSFADE_PACE, now);
        true
    }

    /// The picture and how opaque it is at `now` (`None` at rest: nothing is drawn).
    pub fn show(&self, now: Instant) -> Option<(&Shot, f32)> {
        let alpha = self.fade.alpha(now);
        self.shot
            .as_ref()
            .filter(|_| alpha > 0.003)
            .map(|h| (h, alpha))
    }

    /// Fading: the frame clock is wanted.
    pub fn moving(&self, now: Instant) -> bool {
        self.shot.is_some() && self.fade.moving(now)
    }

    /// Frees the picture once the fade is over (the frame clock's tick).
    pub fn prune(&mut self, now: Instant) {
        if self.shot.is_some() && !self.fade.moving(now) {
            self.shot = None;
        }
    }

    /// The picture is held (it fades, or waits to be freed).
    pub fn has_shot(&self) -> bool {
        self.shot.is_some()
    }

    /// The bytes of the picture held (0 at rest).
    pub fn held_bytes(&self) -> usize {
        self.shot.as_ref().map_or(0, Shot::bytes)
    }
}
