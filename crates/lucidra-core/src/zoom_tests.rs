// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TZ-2 and AC-TZ-5: the levels step in order and stop at both ends; the setting survives a
//! save and a load, and junk falls back to the default level.
use crate::settings::{Settings, load, save};
use crate::zoom::Zoom;

/// AC-TZ-2: Large, Medium, Small, Tiny, Months, Years; the ends do not wrap.
#[test]
fn ac_tz_2_levels_step_in_order_and_stop_at_the_ends() {
    let mut z = Zoom::Large;
    let mut seen = vec![z];
    for _ in 0..8 {
        z = z.smaller();
        if seen.last() != Some(&z) {
            seen.push(z);
        }
    }
    assert_eq!(seen, Zoom::ALL);
    assert_eq!(Zoom::Large.bigger(), Zoom::Large);
    assert_eq!(Zoom::Years.smaller(), Zoom::Years);
    assert_eq!(Zoom::Months.bigger(), Zoom::Tiny);
    assert_eq!(Zoom::default(), Zoom::Medium);
    assert!(Zoom::Months.is_overview() && Zoom::Years.is_overview() && !Zoom::Tiny.is_overview());
}

/// AC-TZ-5: `[library] timeline_zoom` / `videos_zoom` are remembered; a wrong value is the
/// default, the rest of the file still counts.
#[test]
fn ac_tz_5_the_level_is_remembered_per_page_and_junk_falls_back() {
    let dir = std::env::temp_dir().join(format!("lucidra-zoom-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    let mut s = Settings::default();
    assert_eq!(s.library.timeline_zoom, Zoom::Medium);
    s.library.timeline_zoom = Zoom::Months;
    s.library.videos_zoom = Zoom::Tiny;
    save(&path, &s).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("timeline_zoom = \"months\""), "{text}");
    let back = load(&path).0.library;
    assert_eq!(
        (back.timeline_zoom, back.videos_zoom),
        (Zoom::Months, Zoom::Tiny)
    );
    std::fs::write(
        &path,
        "[library]\ntimeline_zoom = \"huge\"\nvideos_zoom = 9\nthumb_cache_gb = 8\n",
    )
    .unwrap();
    let back = load(&path).0.library;
    assert_eq!(
        (back.timeline_zoom, back.videos_zoom),
        (Zoom::Medium, Zoom::Medium)
    );
    assert_eq!(back.thumb_cache_gb, 8);
    let _ = std::fs::remove_dir_all(dir);
}
