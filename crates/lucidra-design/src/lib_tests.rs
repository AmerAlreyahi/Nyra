// SPDX-License-Identifier: GPL-3.0-or-later
#[test]
fn screen_ids_are_unique_and_kebab_case() {
    let all = super::all();
    let mut ids: Vec<String> = all.iter().map(|s| s.id()).collect();
    for id in &ids {
        assert!(
            id.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{id}"
        );
    }
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n, "two screens share an id");
}

/// The brand sheet draws (one variant, 1x): a smoke test of the whole pipeline, SVG and
/// generated images included.
#[test]
fn a_screen_renders() {
    let s = super::all()
        .into_iter()
        .find(|s| s.group == "brand")
        .unwrap();
    let (w, h, px) = super::render::rgba(
        &s,
        super::brand::Accent::Iris,
        lucidra_kit::testing::ThemeId::Sapphire,
        lucidra_kit::testing::Direction::Ltr,
        1.0,
    );
    assert_eq!((w, h), (s.size.width as u32, s.size.height as u32));
    // something besides the window colour was drawn
    assert!(px.chunks(4).any(|p| p != &px[..4]));
}
