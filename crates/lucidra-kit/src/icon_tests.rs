// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/icon.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
#[test]
fn every_icon_is_in_the_subset_font() {
    let script = include_str!("../assets/lucide/subset.sh");
    for icon in super::Icon::ALL {
        let code = format!("U+{:04X}", icon.glyph() as u32);
        assert!(script.contains(&code), "add {code} ({icon:?}) to subset.sh");
    }
}
