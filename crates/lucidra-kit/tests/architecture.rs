// SPDX-License-Identifier: GPL-3.0-or-later
//! Guards of the kit's design, ported from OpenCircle's `app/arch_tests.rs` (the kit's part of
//! it) plus Lucidra's own (renderer-agnostic widgets, the MIT notice on ported files). They read
//! the kit's sources as text, so they run on every OS without drawing anything.
use std::path::{Path, PathBuf};

/// Every `.rs` under `src/` as (path relative to `src/`, source), sorted.
fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, root, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let name = p.strip_prefix(root).unwrap().to_string_lossy();
                let name = name.replace('\\', "/");
                let src = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                out.push((name, src));
            }
        }
    }
    let root = src_dir();
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    out.sort();
    assert!(out.len() > 40, "the kit's sources are found: {}", out.len());
    out
}

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// The shipped part of a file: what comes before its first `#[cfg(test)]`.
fn shipped(src: &str) -> &str {
    src.split("#[cfg(test)]").next().unwrap_or("")
}

/// Code lines only (whole-line comments skipped).
fn code(src: &str) -> impl Iterator<Item = &str> {
    src.lines().filter(|l| !l.trim_start().starts_with("//"))
}

/// The test harness, and the test files (`*_tests.rs`, `tests.rs`) that hold what used to be a
/// file's trailing `#[cfg(test)]` block (the guards that cut at `#[cfg(test)]` skip them).
fn is_test_harness(name: &str) -> bool {
    name.starts_with("testing/") || name.ends_with("_tests.rs") || name.ends_with("/tests.rs")
}

/// No drawn shadow anywhere in the kit: elevation is a rim (a 1 px edge), never a
/// blurred or offset `iced::Shadow` (OpenCircle: tiny-skia draws a shadow outside the part
/// being redrawn and it piles up; Lucidra keeps the same look on wgpu).
#[test]
fn no_drawn_shadows() {
    let mut found = Vec::new();
    for (name, src) in sources() {
        let lines: Vec<&str> = code(&src).collect();
        for (i, line) in lines.iter().enumerate() {
            let opens = line.contains("Shadow {") || line.contains("Shadow::new");
            if !opens {
                continue;
            }
            for l in &lines[i..(i + 8).min(lines.len())] {
                let l = l.trim();
                let blur = l.starts_with("blur_radius:")
                    && !matches!(
                        l.trim_end_matches(',').split(':').nth(1).map(str::trim),
                        Some("0.0" | "0")
                    );
                let offset = l.starts_with("offset:")
                    && !(l.contains("Vector::ZERO") || l.contains("Vector::new(0.0, 0.0)"));
                if blur || offset {
                    found.push(format!("{name}: {l}"));
                }
                if l.starts_with('}') {
                    break;
                }
            }
        }
        // a bare blur outside a `Shadow {` (e.g. a builder) counts too
        for line in code(&src) {
            let l = line.trim();
            if l.contains("blur_radius") && !l.contains("blur_radius: 0.0") {
                found.push(format!("{name}: {l}"));
            }
        }
    }
    found.dedup();
    assert!(found.is_empty(), "drawn shadows: {found:#?}");
}

/// The files that hold colours as data: tokens, the themes and the screen-edge looks.
const PALETTES: [&str; 4] = ["tokens.rs", "themes.rs", "looks.rs", "oled.rs"];

/// A colour written as numbers: `Color::from_rgb*(<digit>…`, `Color::new(<digit>…`, or a
/// `0xRRGGBB` literal.
fn literal_colour(line: &str) -> bool {
    const CALLS: [&str; 5] = [
        "from_rgb(",
        "from_rgba(",
        "from_rgb8(",
        "from_rgba8(",
        "Color::new(",
    ];
    let call = CALLS.iter().any(|c| {
        line.match_indices(c).any(|(i, _)| {
            let rest = line[i + c.len()..].trim_start();
            rest.starts_with(|c: char| c.is_ascii_digit())
        })
    });
    let hex = line.match_indices("0x").any(|(i, _)| {
        let digits: String = line[i + 2..]
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .collect();
        digits.len() == 6
    });
    call || hex
}

/// Every colour the kit draws comes from `tokens` / `themes` (or `looks`, the screen-edge
/// palettes): no colour literal in a component's shipped code.
#[test]
fn every_colour_comes_from_tokens_or_themes() {
    let mut found = Vec::new();
    for (name, src) in sources() {
        if PALETTES.contains(&name.as_str()) || is_test_harness(&name) {
            continue;
        }
        for line in code(shipped(&src)) {
            if literal_colour(line) {
                found.push(format!("{name}: {}", line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "colour literals outside tokens.rs / themes.rs (add a token): {found:#?}"
    );
}

/// The scans see what they forbid.
#[test]
fn the_scans_find_what_they_forbid() {
    assert!(literal_colour("Color::from_rgb8(0x12, 0x34, 0x56)"));
    assert!(literal_colour(
        ".color(Color::from_rgba(1.0, 1.0, 1.0, 0.25))"
    ));
    assert!(literal_colour("let c = hex(0x38bdf8);"));
    assert!(!literal_colour("Color::from_rgb8(r, g, b)"));
    assert!(!literal_colour("theme.c.text"));
    assert!(!literal_colour("let n = 0x10;"));
}

/// The kit depends on nothing of Lucidra or OpenCircle: no app, feature or shared modules
/// (OpenCircle's `crate::shared::*`), and only the dependencies its manifest allows.
#[test]
fn kit_depends_only_on_itself() {
    let mut found = Vec::new();
    for (name, src) in sources() {
        for line in code(&src) {
            for outside in ["crate::shared", "crate::features", "crate::app", "lucidra_"] {
                if line.contains(outside) && !line.contains("lucidra_kit") {
                    found.push(format!("{name}: {}", line.trim()));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "the kit reaches outside itself: {found:#?}"
    );
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    let deps = manifest
        .split("[dependencies]")
        .nth(1)
        .unwrap()
        .split("\n[")
        .next()
        .unwrap();
    let names: Vec<&str> = deps
        .lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.starts_with(' '))
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim()))
        .filter(|k| !k.is_empty())
        .collect();
    const ALLOWED: [&str; 5] = ["iced", "png", "iced_tiny_skia", "iced_runtime", "tiny-skia"];
    for n in &names {
        assert!(
            ALLOWED.contains(n),
            "new kit dependency {n}: justify it, then allow it here"
        );
    }
    assert!(names.contains(&"iced"), "{names:?}");
}

/// ADR 0001: widgets are renderer-agnostic (`iced::advanced` only), so wgpu and tiny-skia
/// draw the same primitives. Only the headless harness (`testing/`) names the CPU renderer, and
/// only the Liquid Glass effect (`glass/`, ADR 0008: a GPU pass over Lucidra's own media; every
/// surface keeps its flat fill on any renderer) names wgpu.
#[test]
fn widgets_are_renderer_agnostic() {
    let mut found = Vec::new();
    for (name, src) in sources() {
        if is_test_harness(&name) || name.starts_with("glass/") {
            continue;
        }
        for line in code(shipped(&src)) {
            for r in [
                "tiny_skia",
                "iced_wgpu",
                "wgpu::",
                "iced_renderer::fallback",
            ] {
                if line.contains(r) {
                    found.push(format!("{name}: {}", line.trim()));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "renderer-specific code in widgets: {found:#?}"
    );
}

/// One scrollbar and one dropdown (OpenCircle owner rule: one design per object): only
/// `scroll.rs` makes an iced scroll area, and nothing uses iced's pick list or combo box.
#[test]
fn one_scrollbar_and_one_dropdown() {
    const IRON: [&str; 5] = [
        "scrollable(",
        "scrollable::default",
        "Scrollable::new",
        "pick_list",
        "combo_box",
    ];
    let mut found = Vec::new();
    for (name, src) in sources() {
        if name == "scroll.rs" {
            continue;
        }
        // (a widget's test file may scroll an iced area to prove it does not)
        if name.ends_with("_tests.rs") {
            continue;
        }
        for line in code(&src) {
            if IRON.iter().any(|w| line.contains(w)) && !line.contains("fn scrollable(") {
                found.push(format!("{name}: {}", line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// Keyboard focus is ONE mechanism (`focus`): every kit press is a focus stop
/// (`focus::press`), or marked `// mouse only: <why>`.
#[test]
fn every_kit_press_is_a_focus_stop() {
    let mut found = Vec::new();
    for (name, src) in sources() {
        if name == "focus.rs" || is_test_harness(&name) {
            continue;
        }
        for line in code(&src) {
            let press = line.contains(".on_press(") || line.contains(".on_press_maybe(");
            if press && !line.contains("// mouse only: ") {
                found.push(format!("{name}: {}", line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "use focus::press, or say why it is mouse only: {found:#?}"
    );
    let dropdown = std::fs::read_to_string(src_dir().join("dropdown.rs")).unwrap();
    for part in ["focus::State", "focus::key(", "focus::shade("] {
        assert!(dropdown.contains(part), "the dropdown's stop lacks {part}");
    }
}

/// Every text the kit draws names a bundled face (`text`'s roles, `ui_font`, `weight`,
/// `mono`): no renderer default or generic family, which the machine's fonts would answer.
#[test]
fn every_text_names_a_bundled_face() {
    const GENERIC: [&str; 7] = [
        "Font::DEFAULT",
        "Font::default()",
        "Font::MONOSPACE",
        "Family::SansSerif",
        "Family::Monospace",
        "Family::Cursive",
        "Family::Fantasy",
    ];
    let mut found = Vec::new();
    for (name, src) in sources() {
        if is_test_harness(&name) {
            continue;
        }
        for line in code(shipped(&src)) {
            if GENERIC.iter().any(|w| line.contains(w)) {
                found.push(format!("{name}: {}", line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// Not components: the kit's data, clock and plumbing (`zoom_input` is an input hook over `wrap`).
const KIT_DATA: [&str; 16] = [
    "drag",
    "dir",
    "fade",
    "lib",
    "looks",
    "motion",
    "oled",
    "oled_tests",
    "oled_review_tests",
    "scale",
    "themes",
    "tokens",
    "upload",
    "wrap",
    "zoom_input",
    "zoom_input_tests",
];

/// Each kit component has its gallery sheet (`testing/gallery.rs`) and its golden images in
/// both themes at 1x and 2x (`tests/fixtures/kit/`).
#[test]
fn every_kit_component_has_a_gallery_sheet() {
    let gallery = std::fs::read_to_string(src_dir().join("testing/gallery.rs")).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kit");
    let mut missing = Vec::new();
    for (name, _) in sources() {
        let Some(c) = name.strip_suffix(".rs") else {
            continue;
        };
        if c.contains('/') || c.ends_with("_tests") || KIT_DATA.contains(&c) {
            continue;
        }
        // a component's sheet is named after it, or a sheet uses it (`<c>::`)
        let has_sheet = gallery.contains(&format!("sheet(\"{c}\""))
            || gallery.contains(&format!("{c}::"))
            || gallery.contains(&format!(" {c},"));
        if !has_sheet {
            missing.push(format!("{c}: add its sheet to testing/gallery.rs"));
        }
    }
    for sheet in gallery
        .match_indices("sheet(\"")
        .map(|(i, _)| gallery[i + 7..].split('"').next().unwrap())
    {
        for theme in ["sapphire", "daylight"] {
            for scale in [1, 2] {
                let png = fixtures.join(format!("{sheet}-{theme}@{scale}x.png"));
                if !png.exists() {
                    missing.push(format!("{} (LUCIDRA_UPDATE_GOLDEN=1)", png.display()));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

/// Every file ported from OpenCircle keeps its MIT notice (PLAN.md §0).
#[test]
fn every_ported_file_keeps_the_mit_notice() {
    for (name, src) in sources() {
        let first = src.lines().next().unwrap_or("");
        assert!(
            first.starts_with("// Ported from OpenCircle")
                && first.contains("LICENSES/MIT-OpenCircle.txt")
                || first.starts_with("// SPDX-License-Identifier: GPL-3.0-or-later"),
            "{name}: starts with neither the OpenCircle MIT notice nor an SPDX line"
        );
    }
}

/// A media tile's hover zoom is its picture's own (`media::picture`), never a transform of the
/// tile clipped to its rectangle (that squares off round corners: owner 2026-12-22), and no tile
/// draws a raw `image`, which would not zoom. Covers the app's files that use `Look::MEDIA` and
/// the kit's and app's cover art.
#[test]
fn media_tiles_zoom_their_picture_not_the_tile() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lucidra-app/src");
    let read = |p: PathBuf| std::fs::read_to_string(&p).unwrap();
    let reactive = read(src_dir().join("anim/reactive.rs"));
    for line in code(&reactive) {
        assert!(
            !line.contains("with_transformation") && !line.contains("with_layer(clip, draw"),
            "the tile is not transformed: {line}"
        );
    }
    let mut files = vec![src_dir().join("now_playing.rs"), app.join("covers.rs")];
    let mut dirs = vec![app];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "rs")
                && read(p.clone()).contains("Look::MEDIA")
            {
                files.push(p);
            }
        }
    }
    assert!(files.len() >= 7, "the media tiles are found: {files:?}");
    let mut found = Vec::new();
    for file in files {
        for line in code(&read(file.clone())) {
            let raw = line
                .match_indices("image(")
                .any(|(i, _)| !line[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_'));
            if raw || line.contains("Image::new(") {
                found.push(format!("{}: {}", file.display(), line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "use media::picture: {found:#?}");
}
