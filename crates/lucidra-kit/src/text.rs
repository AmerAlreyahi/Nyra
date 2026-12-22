// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/text.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The UI's fonts and text styles: the design's font stack, its mono font,
//! and `text(Role, s)`, a line of text in a type role (`tokens::Role`) in the
//! theme's text colour.
use iced::Font;
use iced::font::Weight;
use iced::widget::text::{IntoFragment, Text};

use super::themes;
use super::tokens::Role;

/// Every font the UI registers at start (`app::run`; the headless renders too):
/// the icons, Inter (the UI font where Segoe UI is missing), Noto Sans
/// Arabic (Arabic where the UI font has none) and the design's mono font
/// (`MONO`: a Latin subset of JetBrains Mono, weights 400-600, plus ▴ ▾ ✓ → Δ).
/// OFL licences in `assets/fonts/`.
pub const FONTS: [&[u8]; 4] = [
    super::icon::FONT_BYTES,
    include_bytes!("../assets/fonts/Inter.ttf"),
    include_bytes!("../assets/fonts/NotoSansArabic.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono.ttf"),
];

/// The design's `.mono` text (file names, versions, sizes, paths).
pub const MONO: Font = Font::with_name("JetBrains Mono");

/// The UI font, the design's stack: Segoe UI Variable Text, else Segoe UI
/// (Windows), else the bundled Inter. Picked once, from the fonts on this PC.
///
/// In a right-to-left view (`kit::dir`) it is always the bundled Inter: Arabic
/// then comes from the bundled Noto Sans Arabic on every OS, so Windows 10
/// (Segoe UI has Arabic of its own) looks as Windows 11 (Segoe UI Variable
/// has none) and as the goldens do (ARABIC_UI_SPEC.md decision 6).
pub fn ui_font() -> Font {
    Font::with_name(match super::dir::rtl() {
        true => BUNDLED,
        false => ui_font_name(),
    })
}

/// The bundled UI face (`FONTS`).
const BUNDLED: &str = "Inter";

/// The bundled Arabic face (`FONTS`), the fallback for Arabic in every font.
const ARABIC: &str = "Noto Sans Arabic";

/// The bundled variable faces (`wght` 400-700; mono 400-600).
const VARIABLE: [&str; 3] = [BUNDLED, ARABIC, "JetBrains Mono"];

/// Registers each `VARIABLE` face at every weight.
///
/// The text engine (cosmic-text) takes a named family's face only at exactly
/// the asked weight, else the first face of ANY family at that weight that
/// has the characters, and a variable font is registered once, at its
/// default (400). So a 500/600/700 Inter (labels, bold markdown, the Snip
/// text tool) was drawn by the system's face of that weight (Ubuntu Sans
/// SemiBold, DejaVu Sans Bold, Segoe UI Bold), and Arabic in a 500 role by
/// whatever face had some Arabic: unjoined, spaced letters. The extra entries
/// share the font's bytes; each is drawn at its weight (the `wght` axis).
/// A character none of them has still falls to the system's faces.
fn every_weight(db: &mut iced::advanced::graphics::text::cosmic_text::fontdb::Database) {
    use iced::advanced::graphics::text::cosmic_text::fontdb;
    let ours: Vec<fontdb::FaceInfo> = (db.faces())
        .filter(|f| matches!(f.source, fontdb::Source::Binary(_)))
        .filter(|f| {
            f.families
                .iter()
                .any(|(name, _)| VARIABLE.contains(&name.as_str()))
        })
        .cloned()
        .collect();
    for face in ours {
        for weight in (100..=900).step_by(100) {
            if weight != face.weight.0 {
                db.push_face_info(fontdb::FaceInfo {
                    weight: fontdb::Weight(weight),
                    ..face.clone()
                });
            }
        }
    }
}

/// Loads `FONTS` into the UI's font system (once; iced's own load of the same
/// bytes is then a no-op) and registers the bundled faces at every weight
/// (`every_weight`).
pub fn load() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        #[cfg(all(feature = "testing", not(windows)))]
        use iced::advanced::graphics::text::cosmic_text::fontdb;
        let mut fonts = iced::advanced::graphics::text::font_system()
            .write()
            .expect("font system");
        for f in FONTS {
            fonts.load_font(f.into());
        }
        let db = fonts.raw().db_mut();
        every_weight(db);
        // Tests draw with the bundled faces ONLY (goldens must not depend on
        // the machine's fonts: a character they lack is the same "missing
        // glyph" box on every machine, not whatever face this one falls back
        // to). Windows keeps its own fonts: its goldens are not compared
        // (`golden::enabled`) and the UI font there is Segoe UI.
        #[cfg(all(feature = "testing", not(windows)))]
        {
            let system: Vec<_> = (db.faces())
                .filter(|f| !matches!(f.source, fontdb::Source::Binary(_)))
                .map(|f| f.id)
                .collect();
            for id in system {
                db.remove_face(id);
            }
        }
    });
}

pub fn ui_font_name() -> &'static str {
    static FONT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        load();
        let mut fonts = iced::advanced::graphics::text::font_system()
            .write()
            .expect("font system");
        let db = fonts.raw().db();
        let found = |name: &&str| {
            db.faces()
                .any(|f| f.families.iter().any(|(family, _)| family == name))
        };
        ["Segoe UI Variable Text", "Segoe UI"]
            .into_iter()
            .find(found)
            .unwrap_or(BUNDLED)
    })
}

/// The UI font at a weight (the design's 500 / 600).
pub fn weight(weight: Weight) -> Font {
    Font {
        weight,
        ..ui_font()
    }
}

/// The mono font at a weight.
pub fn mono(weight: Weight) -> Font {
    Font { weight, ..MONO }
}

/// How wide `s` is on one line at `size` px in `font`.
pub fn width(s: &str, size: f32, font: Font) -> f32 {
    laid_out(s, size, font, None).1
}

/// `s` cut with "…" to fit `room` px on one line at `size` px in `font` (the
/// design's `truncate`); as it is when it fits.
pub fn cut(s: &str, size: f32, font: Font, room: f32) -> String {
    if width(s, size, font) <= room {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let fits = |n: usize| {
        let t: String = chars[..n].iter().collect();
        width(&format!("{}…", t.trim_end()), size, font) <= room
    };
    // the longest start that fits, by halving (shaping is the cost)
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) { lo = mid } else { hi = mid - 1 }
    }
    let t: String = chars[..lo].iter().collect();
    format!("{}…", t.trim_end())
}

/// One line of `s` in `role` and `colour` that never runs past its room: cut with "…" before
/// the room's end, measured at layout (where the room is known; `iced::widget::responsive`), so a
/// long label stops short of its card's edge in any window size, language and interface scale
/// (polish 2026-12-07: no text touching or crossing a card's edge). As wide as its room, the line
/// at the reading start. The cut is cached per (text, size, font, room): a frame that changes
/// nothing shapes nothing.
pub fn line<'a, M: 'a>(role: Role, s: &str, colour: iced::Color) -> iced::Element<'a, M> {
    placed_line(role, s, colour, super::dir::start())
}

/// [`line`] in the middle of its room (a caption under a round picture).
pub fn line_centred<'a, M: 'a>(role: Role, s: &str, colour: iced::Color) -> iced::Element<'a, M> {
    placed_line(role, s, colour, iced::alignment::Horizontal::Center)
}

fn placed_line<'a, M: 'a>(
    role: Role,
    s: &str,
    colour: iced::Color,
    at: iced::alignment::Horizontal,
) -> iced::Element<'a, M> {
    let full = based(s.into(), role.mono).into_owned();
    let (px, font) = (size(role), font(role));
    iced::widget::responsive(move |room| {
        let shown = cut_cached(&full, px, font, room.width);
        iced::widget::container(
            iced::widget::text(shown)
                .size(px)
                .font(font)
                .color(colour)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(iced::Fill)
        .align_x(at)
        .into()
    })
    .width(iced::Fill)
    .height(iced::Shrink)
    .into()
}

/// The most cuts `cut_cached` keeps (then it starts again: labels on screen are a few dozen).
// ponytail: the whole cache is dropped when full; an LRU if a screen ever holds > 512 labels.
const CUTS: usize = 512;

thread_local! {
    static CUT: std::cell::RefCell<std::collections::HashMap<(String, u32, Font, u32), String>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// `cut`, remembered per (text, size, font, whole px of room).
fn cut_cached(s: &str, size: f32, font: Font, room: f32) -> String {
    let room_px = match room.is_finite() {
        true => room.max(0.0).floor() as u32,
        false => u32::MAX,
    };
    let key = (s.to_string(), size.to_bits(), font, room_px);
    if let Some(hit) = CUT.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let shown = match room_px {
        u32::MAX => s.to_string(),
        px => cut(s, size, font, px as f32),
    };
    CUT.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CUTS {
            c.clear();
        }
        c.insert(key, shown.clone());
    });
    shown
}

/// `s` cut in the middle with "…" to fit `room` px (an id keeps its end:
/// ":free", a version); as it is when it fits.
pub fn cut_middle(s: &str, size: f32, font: Font, room: f32) -> String {
    if width(s, size, font) <= room {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let with = |k: usize| {
        let tail = k / 3;
        let head: String = chars[..k - tail].iter().collect();
        let tail: String = chars[chars.len() - tail..].iter().collect();
        format!("{}…{}", head.trim_end(), tail.trim_start())
    };
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&with(mid), size, font) <= room {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    with(lo)
}

/// The first of `texts` (longest first) that fits `room` px on one line at
/// `size` in the UI font, else the last: a placeholder is never cut off.
pub fn fitting<'a>(texts: &[&'a str], size: f32, room: f32) -> &'a str {
    let fits = |t: &&str| width(t, size, ui_font()) <= room;
    texts
        .iter()
        .copied()
        .find(fits)
        .unwrap_or(texts[texts.len() - 1])
}

/// How many lines `s` takes at `size` px in `font`, wrapped at `wrap` px.
pub fn lines(s: &str, size: f32, font: Font, wrap: f32) -> usize {
    laid_out(s, size, font, Some(wrap)).0
}

/// `s` laid out (wrapped at `wrap`, else on one line): its line count and widest line.
fn laid_out(s: &str, size: f32, font: Font, wrap: Option<f32>) -> (usize, f32) {
    use iced::advanced::graphics::text::cosmic_text::{
        Attrs, Buffer, Family, Metrics, Shaping, Weight as W,
    };
    let ui = ui_font_name(); // (loads the fonts, takes the same lock: before ours)
    let family = match font.family {
        iced::font::Family::Name(name) => Family::Name(name),
        _ => Family::Name(ui),
    };
    let weight = match font.weight {
        Weight::Thin => 100,
        Weight::ExtraLight => 200,
        Weight::Light => 300,
        Weight::Normal => 400,
        Weight::Medium => 500,
        Weight::Semibold => 600,
        Weight::Bold => 700,
        Weight::ExtraBold => 800,
        Weight::Black => 900,
    };
    // measured as drawn (`text`): with the UI's base direction mark
    let mono = font.family == MONO.family;
    let based = based(s.into(), mono);
    let s = based.as_ref();
    let mut fonts = iced::advanced::graphics::text::font_system()
        .write()
        .expect("font system");
    let fs = fonts.raw();
    let mut buf = Buffer::new(fs, Metrics::new(size, size * 1.5));
    buf.set_size(fs, wrap, None);
    let attrs = Attrs::new().family(family).weight(W(weight));
    // shaped as the text widget shapes it (iced's `Shaping::Auto`): ASCII
    // unkerned, anything else advanced; kerned Latin measured narrower than
    // drawn, and a pill's label wrapped
    let shaping = match s.is_ascii() {
        true => Shaping::Basic,
        false => Shaping::Advanced,
    };
    buf.set_text(fs, s, &attrs, shaping, None);
    buf.shape_until_scroll(fs, false);
    (buf.layout_runs()).fold((0, 0.0), |(n, w), r| (n + 1, f32::max(w, r.line_w)))
}

/// The font of `role`.
pub fn font(role: Role) -> Font {
    match role.mono {
        true => mono(role.weight),
        false => weight(role.weight),
    }
}

/// A RIGHT-TO-LEFT MARK: the first strong character of a run, so the text
/// engine gives it the right-to-left base direction (a paragraph takes the
/// direction of its first strong letter: a Latin-first Arabic sentence was an
/// LTR paragraph, laid out and aligned from the left). Zero width.
const RLM: char = '\u{200F}';

/// `s` with the UI's base direction when the view is right to left (`RLM`);
/// as it is left to right, in the mono font (key caps, paths, versions stay
/// Latin), when empty and when it starts with a direction mark already (every
/// string-table Arabic string does).
fn based<'a>(s: std::borrow::Cow<'a, str>, mono: bool) -> std::borrow::Cow<'a, str> {
    match super::dir::rtl() && !mono && !s.is_empty() && !s.starts_with(RLM) {
        true => format!("{RLM}{s}").into(),
        false => s,
    }
}

/// `s` in `role`: its size and font, in the theme's text colour (a section
/// head upper case and muted). In a right-to-left UI the run's base
/// direction is the UI's, whatever its first letter is (`based`); text with
/// a direction of its own is `own`.
pub fn text<'a>(role: Role, s: impl IntoFragment<'a>) -> Text<'a> {
    run(role, s, true)
}

/// `s` in `role` with the direction of its OWN content (the first strong
/// letter): a chat message, a provider's message as received.
pub fn own<'a>(role: Role, s: impl IntoFragment<'a>) -> Text<'a> {
    run(role, s, false)
}

fn run<'a>(role: Role, s: impl IntoFragment<'a>, base: bool) -> Text<'a> {
    let c = &themes::current().c;
    let (line, colour) = match role == Role::SECTION {
        true => (s.into_fragment().to_uppercase().into(), c.text_muted),
        false => (s.into_fragment(), c.text),
    };
    let line = match base {
        true => based(line, role.mono),
        false => line,
    };
    iced::widget::text(line)
        .size(size(role))
        .font(font(role))
        .color(colour)
}

/// The size `role` is drawn at: 1 px larger in Arabic (not the mono roles:
/// paths, versions and key names stay Latin).
pub fn size(role: Role) -> f32 {
    zoom()
        * match role.mono {
            true => super::scale::half(role.size),
            false => super::dir::size(super::scale::half(role.size)),
        }
}

thread_local! {
    static ZOOM: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// The text zoom of the view being built (1 = none; `zoomed`).
pub fn zoom() -> f32 {
    ZOOM.get()
}

/// `view` built with every kit text size times `zoom` (the AI chat's Ctrl+=
/// / Ctrl+-: one factor through its whole view, also where it is drawn inside
/// the overlay, so no window scale). Sizes are read while a view is built,
/// so the scope covers them all.
pub fn zoomed<T>(zoom: f32, view: impl FnOnce() -> T) -> T {
    let before = ZOOM.replace(zoom);
    let built = view();
    ZOOM.set(before);
    built
}

/// `s` in `role`, in the secondary text colour (a description, a note).
pub fn sub<'a>(role: Role, s: impl IntoFragment<'a>) -> Text<'a> {
    text(role, s).color(themes::current().c.text_sub)
}

/// A wrapped paragraph in a box as wide as its room (a card's lines): right
/// to left it fills the room and starts at its right edge, where a column
/// that is not start-aligned would leave it at the left. Left to right it is
/// as it was. (The lines themselves wrap inside the room: a line with a Latin
/// name in Arabic was laid out wider than its room by the text engine until
/// its vendored fix, `vendor/cosmic-text`.)
pub fn paragraph(line: Text<'_>) -> Text<'_> {
    match super::dir::rtl() {
        true => line
            .width(iced::Fill)
            .align_x(iced::widget::text::Alignment::Right),
        false => line,
    }
}

/// `s` in `role`, in the muted text colour (a footer's aside).
pub fn muted<'a>(role: Role, s: impl IntoFragment<'a>) -> Text<'a> {
    text(role, s).color(themes::current().c.text_muted)
}

/// `s` in `role`, in the theme's accent (a handle, a link-like name).
pub fn accent<'a>(role: Role, s: impl IntoFragment<'a>) -> Text<'a> {
    text(role, s).color(themes::current().c.accent)
}

/// `s` in `role`, in `DANGER` (what is wrong with a value).
pub fn error<'a>(role: Role, s: impl IntoFragment<'a>) -> Text<'a> {
    text(role, s).color(super::tokens::fixed::DANGER)
}

/// A line of text is this many times its font size tall wherever its box
/// clips it (text fields): Arabic with every vowel mark stays inside
/// (Noto Sans Arabic inks about 1.6 times its size).
pub const LINE: f32 = 1.7;

/// The line height of `styled` text (times its size).
pub const LINKED_LINE: f32 = 1.65;

/// How a run of `styled` text is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// The secondary text colour.
    Plain,
    /// The main text colour, 600 (a bold label).
    Strong,
    /// A key or name (inline code): mono on `hover`, radius 4.
    Key,
}

/// Notes text (the What's new card): runs of `Ink`, links in the accent that
/// reach `on_link` only when clicked, in `role`, wrapped.
pub fn styled<'a, Message: 'a>(
    parts: impl IntoIterator<Item = (&'a str, Ink, Option<&'a str>)>,
    role: Role,
    on_link: impl Fn(String) -> Message + 'a,
) -> iced::Element<'a, Message> {
    use iced::widget::{rich_text, span};
    let c = &themes::current().c;
    let spans: Vec<iced::widget::text::Span<'a, String>> = (parts.into_iter())
        .map(|(s, ink, link)| {
            let run = match ink {
                Ink::Plain => span(s).color(c.text_sub),
                Ink::Strong => span(s).color(c.text).font(weight(Weight::Semibold)),
                Ink::Key => span(s)
                    .color(c.text)
                    .font(mono(Weight::Medium))
                    .background(c.hover)
                    .border(iced::Border::default().rounded(4.0))
                    .padding([0.0, 3.0]),
            };
            match link {
                Some(url) => run.color(c.accent).underline(true).link(url.to_string()),
                None => run,
            }
        })
        .collect();
    rich_text(spans)
        .size(role.size)
        .font(font(role))
        .line_height(LINKED_LINE)
        .on_link_click(on_link)
        .into()
}

/// `s` in `role` with the byte ranges `marks` (the words a search matched) in the accent, bold
/// (the search card's title). No marks: plain `text`.
pub fn marked<'a, Message: 'a>(
    role: Role,
    s: &str,
    marks: &[(usize, usize)],
) -> iced::Element<'a, Message> {
    use iced::widget::{rich_text, span};
    if marks.is_empty() {
        return text(role, s.to_string()).into();
    }
    let c = &themes::current().c;
    let mut spans: Vec<iced::widget::text::Span<'a, ()>> = Vec::new();
    let mut at = 0;
    for &(a, b) in marks {
        if a > at {
            spans.push(span(s[at..a].to_string()).color(c.text));
        }
        spans.push(
            span(s[a..b].to_string())
                .color(c.accent)
                .font(weight(Weight::Bold)),
        );
        at = b;
    }
    if at < s.len() {
        spans.push(span(s[at..].to_string()).color(c.text));
    }
    rich_text(spans).size(size(role)).font(font(role)).into()
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
