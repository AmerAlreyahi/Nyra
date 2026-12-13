// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/text.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use iced::advanced::graphics::text::cosmic_text::{
    Attrs, Buffer, Family, Metrics, Shaping, Weight as W,
};

/// The ink of `sample` in `family` at `size` px laid out in one `LINE` line:
/// (top, bottom) in px from the line's top.
fn ink(sample: &str, family: &str, size: f32) -> (f32, f32) {
    use iced::advanced::graphics::text::cosmic_text::{FontSystem, SwashCache, fontdb};
    let mut db = fontdb::Database::new();
    for f in super::FONTS {
        db.load_font_data(f.to_vec());
    }
    let mut fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
    let mut buf = Buffer::new(&mut fs, Metrics::new(size, size * super::LINE));
    let attrs = Attrs::new().family(Family::Name(family));
    buf.set_text(&mut fs, sample, &attrs, Shaping::Advanced, None);
    buf.shape_until_scroll(&mut fs, false);
    let mut cache = SwashCache::new();
    let (mut top, mut bottom) = (f32::MAX, f32::MIN);
    for run in buf.layout_runs() {
        for glyph in run.glyphs {
            let p = glyph.physical((0.0, 0.0), 1.0);
            let Some(img) = cache.get_image(&mut fs, p.cache_key) else {
                continue;
            };
            if img.placement.height == 0 {
                continue;
            }
            let y = run.line_y + p.y as f32 - img.placement.top as f32;
            top = top.min(y);
            bottom = bottom.max(y + img.placement.height as f32);
        }
    }
    (top, bottom)
}

/// Windows' own fonts are in the font system: the UI font is Segoe UI, as
/// on every Windows PC (a test that planted SystemRoot left them out, and
/// every screen was drawn without them).
#[cfg(windows)]
#[test]
fn the_ui_font_on_windows_is_segoe_ui() {
    assert_ne!(super::ui_font_name(), "Inter", "Windows' fonts not loaded");
}

/// A field's line holds the tallest Latin and Arabic text (accents, Arabic
/// marks above and below): a text field clips to its line (#53).
#[test]
fn a_line_holds_latin_and_arabic_marks() {
    let line = 14.0 * super::LINE;
    for (sample, family) in [
        ("ÅÉÎÕÛ jgpqy ÇŞ", "Inter"),
        ("إِنَّ الْعِلْمَ نُورٌ ضِّ", "Noto Sans Arabic"),
    ] {
        let (top, bottom) = ink(sample, family, 14.0);
        assert!(
            top >= 0.0 && bottom <= line,
            "{family}: ink {top}..{bottom} outside the {line} px line"
        );
    }
}

/// Arabic is drawn by the bundled Arabic face at every weight a role uses,
/// in the UI font and in `MONO` (it fell to another face at 500 and in
/// mono: unjoined, spaced letters).
#[test]
fn arabic_comes_from_the_arabic_face_at_every_weight() {
    const WORDS: &str = "بحث في المتصفح";
    let ui = super::ui_font_name();
    let mut wrong = Vec::new();
    let mut fonts = iced::advanced::graphics::text::font_system()
        .write()
        .unwrap();
    let fs = fonts.raw();
    for family in [ui, "JetBrains Mono"] {
        for weight in [400, 500, 600, 700] {
            let mut buf = Buffer::new(fs, Metrics::new(12.0, 18.0));
            let attrs = Attrs::new().family(Family::Name(family)).weight(W(weight));
            buf.set_text(fs, WORDS, &attrs, Shaping::Advanced, None);
            buf.shape_until_scroll(fs, false);
            let glyphs: Vec<_> = (buf.layout_runs())
                .flat_map(|r| r.glyphs.iter())
                .filter(|g| !WORDS[g.start..g.end].trim().is_empty())
                .map(|g| g.font_id)
                .collect();
            assert!(!glyphs.is_empty());
            for id in glyphs {
                let name = fs.db().face(id).unwrap().families[0].0.clone();
                // Windows' Segoe UI has its own shaped Arabic; the bug was a
                // fallback without Arabic shaping (DejaVu on Linux).
                if name != super::ARABIC && name != "Segoe UI" {
                    wrong.push(format!("{family} at {weight}: {name}"));
                }
            }
        }
    }
    drop(fonts);
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// The mono readouts' signs (the ruler's `·` and `Δ`) are in the bundled
/// subset: a sign it lacks falls to whatever face the machine has, and is
/// drawn another width there (CI's goldens differed from a dev machine's).
#[test]
fn mono_text_signs_come_from_the_mono_face() {
    const SIGNS: &str = "500 px · Δx 300 · Δy 400 · 333 at 150 % ▴▾✓→";
    super::load();
    let mut fonts = iced::advanced::graphics::text::font_system()
        .write()
        .unwrap();
    let fs = fonts.raw();
    let mut buf = Buffer::new(fs, Metrics::new(12.0, 18.0));
    let attrs = Attrs::new().family(Family::Name("JetBrains Mono"));
    buf.set_text(fs, SIGNS, &attrs, Shaping::Advanced, None);
    buf.shape_until_scroll(fs, false);
    let other: Vec<_> = (buf.layout_runs())
        .flat_map(|r| r.glyphs.iter())
        .filter(|g| fs.db().face(g.font_id).unwrap().families[0].0 != "JetBrains Mono")
        .map(|g| &SIGNS[g.start..g.end])
        .collect();
    drop(fonts);
    assert!(other.is_empty(), "not in the mono face: {other:?}");
}

/// A 500/600/700 Inter is drawn by Inter, even where the machine has
/// another face of exactly that weight (Linux's DejaVu Sans Bold, Ubuntu
/// Sans SemiBold): bold markdown, the Snip text tool and the hover chip's
/// title were drawn by the system's face (or by none at all).
#[test]
fn every_weight_is_drawn_by_the_bundled_face_beside_a_system_face() {
    use iced::advanced::graphics::text::cosmic_text::{FontSystem, fontdb};
    let mut db = fontdb::Database::new();
    for f in super::FONTS {
        db.load_font_data(f.to_vec());
    }
    // a "system" Latin face at each weight a role uses, named as one the
    // engine's script fallback asks for first (Inter's bytes: its glyphs
    // cover the same text)
    let inter = (db.faces())
        .find(|f| f.families[0].0 == "Inter")
        .unwrap()
        .clone();
    for weight in [500, 600, 700] {
        db.push_face_info(fontdb::FaceInfo {
            families: vec![("DejaVu Sans".into(), fontdb::Language::English_UnitedStates)],
            weight: fontdb::Weight(weight),
            ..inter.clone()
        });
    }
    super::every_weight(&mut db);
    let mut fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
    let mut wrong = Vec::new();
    for (family, weight) in [("Inter", 500), ("Inter", 600), ("Inter", 700)] {
        let mut buf = Buffer::new(&mut fs, Metrics::new(12.0, 18.0));
        let attrs = Attrs::new().family(Family::Name(family)).weight(W(weight));
        buf.set_text(&mut fs, "Key Action", &attrs, Shaping::Advanced, None);
        buf.shape_until_scroll(&mut fs, false);
        for g in buf.layout_runs().flat_map(|r| r.glyphs.iter()) {
            let face = fs.db().face(g.font_id).unwrap().families[0].0.clone();
            if face != family || g.font_weight.0 != weight {
                wrong.push(format!("{family} {weight}: {face} {}", g.font_weight.0));
            }
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// In a right-to-left UI a run takes the UI's base direction whatever its
/// first letter is (a Latin-first Arabic sentence, a Latin-only label), the
/// Latin words inside stay in order; the exceptions stay as they are.
#[test]
fn a_right_to_left_ui_gives_every_run_its_base_direction() {
    use super::{RLM, based, own, text, width};
    use crate::testing::shot;
    use crate::tokens::Role;
    use crate::{dir, text::ui_font};
    let size = iced::Size::new(400.0, 200.0);
    let sentence = "Google Lens \u{623}\u{648} \u{628}\u{62d}\u{62b} Google";
    let off = |view: iced::Element<'static, ()>, rtl| shot::off_base_direction(view, size, rtl);
    {
        let _ar = dir::scope(true);
        // Latin-first sentence, a Latin-only label: right-to-left paragraphs
        assert!(off(text(Role::NOTE, sentence).into(), true).is_empty());
        assert!(off(text(Role::CONTROL, "Latin Label").into(), true).is_empty());
        // the Latin run keeps its order: its words are not reversed
        let marked = based(sentence.into(), false);
        assert!(marked.trim_start_matches(RLM).starts_with("Google Lens"));
        // exceptions: mono (key caps, paths), a mark already there, own direction, empty
        assert_eq!(based("Ctrl+C".into(), true), "Ctrl+C");
        assert_eq!(based("\u{200F}abc".into(), false), "\u{200F}abc");
        assert_eq!(based("".into(), false), "");
        assert!(off(text(Role::KEYCAP, "Ctrl+C").into(), true).is_empty());
        assert_eq!(
            off(own(Role::NOTE, "Hello world").into(), true),
            ["Hello world"]
        );
        // measured as drawn
        assert!(width("Latin Label", 13.0, ui_font()) > 0.0);
    }
    // left to right: untouched
    assert_eq!(based("Latin".into(), false), "Latin");
    assert!(off(text(Role::NOTE, sentence).into(), false).is_empty());
}
