// SPDX-License-Identifier: GPL-3.0-or-later
use super::is_saver;

/// AC-SAVER-2 (Linux seam): only the `power-saver` profile is the OS saver.
#[test]
fn ac_saver_2_only_power_saver_is_the_saver() {
    assert!(is_saver("power-saver"));
    for p in ["balanced", "performance", "", "Power-Saver", "power-saver "] {
        assert!(!is_saver(p), "{p:?}");
    }
}

/// A laptop's battery counts; a mouse's battery (scope Device) and a mains supply do not.
#[test]
fn only_a_system_battery_makes_a_laptop() {
    let dir = std::env::temp_dir().join(format!("nyra-psu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let supply = |name: &str, kind: &str, scope: Option<&str>| {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("type"), format!("{kind}\n")).unwrap();
        if let Some(s) = scope {
            std::fs::write(d.join("scope"), format!("{s}\n")).unwrap();
        }
    };
    supply("AC", "Mains", None);
    supply("hidpp_battery_0", "Battery", Some("Device"));
    assert!(!super::battery_in(&dir), "a desktop with a wireless mouse");
    supply("BAT0", "Battery", None);
    assert!(super::battery_in(&dir), "a laptop");
    assert!(!super::battery_in(&dir.join("missing")));
    let _ = std::fs::remove_dir_all(&dir);
}
