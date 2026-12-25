// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-upd-chan-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// AC-UPD-1 (g): no channel file is unmanaged; every installer's word is read back.
#[test]
fn ac_upd_1_channel_comes_from_the_file() {
    let d = scratch("a");
    let exe = d.join("nyra");
    assert_eq!(detect(&exe), Channel::Unmanaged);
    for c in [
        Channel::Setup,
        Channel::Msix,
        Channel::Zip,
        Channel::Tar,
        Channel::AppImage,
        Channel::Dmg,
        Channel::Store,
    ] {
        std::fs::write(d.join("channel"), format!("{}\r\n", c.word())).unwrap();
        assert_eq!(detect(&exe), c);
    }
    std::fs::write(d.join("channel"), "junk").unwrap();
    assert_eq!(detect(&exe), Channel::Unmanaged);
    assert!(!Channel::Store.self_updates() && !Channel::Unmanaged.self_updates());
}

/// The macOS bundle keeps the file in Resources, next to MacOS/nyra.
#[test]
fn ac_upd_1_macos_channel_file_is_in_resources() {
    let d = scratch("b");
    std::fs::create_dir_all(d.join("Contents/MacOS")).unwrap();
    std::fs::create_dir_all(d.join("Contents/Resources")).unwrap();
    std::fs::write(d.join("Contents/Resources/channel"), "dmg\n").unwrap();
    assert_eq!(detect(&d.join("Contents/MacOS/nyra")), Channel::Dmg);
}
