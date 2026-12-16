// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-SCALE-1: Auto's table — the reference screen is 100 %, a bigger screen scales with its
/// smaller ratio, in 5 % steps, within 90–150 %.
#[test]
fn ac_scale_1_auto_follows_the_screen() {
    let cases = [
        // the owner's laptop: 2880 × 1800 at 200 %
        ((1440.0, 900.0), 100),
        // the owner's monitor: 1920 × 1080 at 100 %
        ((1920.0, 1080.0), 120),
        ((1920.0, 1200.0), 135),
        ((1680.0, 1050.0), 115),
        // 2560 × 1440 at 100 %: 160 % clamped
        ((2560.0, 1440.0), 150),
        // 3840 × 2160 at 150 %: logical 2560 × 1440
        ((3840.0 / 1.5, 2160.0 / 1.5), 150),
        // 3840 × 2160 at 200 %: logical 1920 × 1080
        ((1920.0, 1080.0), 120),
        // ultrawide 3440 × 1440: the height decides
        ((3440.0, 1440.0), 150),
        ((2560.0, 1080.0), 120),
        // tiny screens clamp at 90 %
        ((1366.0, 768.0), 90),
        ((1280.0, 800.0), 90),
        ((1024.0, 600.0), 90),
    ];
    for (screen, want) in cases {
        assert_eq!(auto_percent(screen), want, "{screen:?}");
    }
    // nonsense reads as 100 %
    assert_eq!(auto_percent((0.0, 900.0)), 100);
    assert_eq!(auto_percent((f32::NAN, 900.0)), 100);
}

/// AC-SCALE-3: a manual choice overrides Auto on every screen; Auto with no screen known
/// yet uses the last screen's percent.
#[test]
fn ac_scale_3_manual_overrides_auto() {
    let big = Some((2560.0, 1440.0));
    assert_eq!(InterfaceSize::Percent(110).percent(big, 100), 110);
    assert_eq!(InterfaceSize::Percent(90).percent(None, 150), 90);
    assert_eq!(InterfaceSize::Auto.percent(big, 100), 150);
    assert_eq!(InterfaceSize::Auto.percent(None, 120), 120);
    assert_eq!(
        InterfaceSize::Auto.percent(None, 0),
        AUTO_MIN,
        "junk clamps"
    );
}

/// The monitor size iced reports is divided by the app's own factor too: put it back.
#[test]
fn ac_scale_2_reported_monitor_size_is_put_back_into_os_logical_px() {
    // 1920 × 1080 at 100 % while the app runs at 120 %: iced says 1600 × 900
    let screen = os_logical((1600.0, 900.0), 120);
    assert!((screen.0 - 1920.0).abs() < 0.01 && (screen.1 - 1080.0).abs() < 0.01);
    assert_eq!(auto_percent(screen), 120, "stable: no feedback loop");
}

#[test]
fn interface_size_reads_and_writes_as_toml() {
    #[derive(Serialize, Deserialize)]
    struct W {
        s: InterfaceSize,
    }
    let read = |t: &str| toml::from_str::<W>(t).unwrap().s;
    assert_eq!(read("s = \"auto\""), InterfaceSize::Auto);
    assert_eq!(read("s = 125"), InterfaceSize::Percent(125));
    assert_eq!(
        read("s = 120"),
        InterfaceSize::Percent(125),
        "snaps to a choice"
    );
    assert_eq!(read("s = \"big\""), InterfaceSize::Auto);
    assert_eq!(read("s = -3"), InterfaceSize::Auto);
    let out = toml::to_string(&W {
        s: InterfaceSize::Percent(110),
    })
    .unwrap();
    assert_eq!(out.trim(), "s = 110");
    let out = toml::to_string(&W {
        s: InterfaceSize::Auto,
    })
    .unwrap();
    assert_eq!(out.trim(), "s = \"auto\"");
}
