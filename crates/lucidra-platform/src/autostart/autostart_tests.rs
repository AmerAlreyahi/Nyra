// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-autostart-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// AC-SET2-2: the command is `"<exe>" --tray`.
#[test]
fn ac_set2_2_command_is_exe_and_tray() {
    assert_eq!(
        command(Path::new("/opt/Nyra/nyra")),
        "\"/opt/Nyra/nyra\" --tray"
    );
}

/// AC-SET2-2: on writes the Linux entry for this exe, off removes it (and removing twice is fine).
#[test]
fn ac_set2_2_login_entry_points_at_this_exe_linux() {
    let dir = scratch("linux");
    let exe = Path::new("/opt/Nyra/nyra");
    linux::set(&dir, true, exe).unwrap();
    assert_eq!(
        linux::command(&dir).unwrap().as_deref(),
        Some("\"/opt/Nyra/nyra\" --tray")
    );
    assert!(
        std::fs::read_to_string(dir.join("nyra.desktop"))
            .unwrap()
            .contains("X-GNOME-Autostart-enabled=true")
    );
    linux::set(&dir, false, exe).unwrap();
    assert_eq!(linux::command(&dir).unwrap(), None);
    linux::set(&dir, false, exe).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-SET2-2: the macOS LaunchAgent runs `<exe> --tray` at load and off removes it.
#[test]
fn ac_set2_2_login_entry_points_at_this_exe_macos() {
    let dir = scratch("macos");
    let exe = Path::new("/Applications/Nyra.app/Contents/MacOS/nyra");
    macos::set(&dir, true, exe).unwrap();
    let text =
        std::fs::read_to_string(dir.join("io.github.ameralreyahi.Lucidra.login.plist")).unwrap();
    assert!(text.contains("<key>RunAtLoad</key><true/>"));
    assert_eq!(
        macos::command(&dir).unwrap().as_deref(),
        Some("\"/Applications/Nyra.app/Contents/MacOS/nyra\" --tray")
    );
    macos::set(&dir, false, exe).unwrap();
    assert_eq!(macos::command(&dir).unwrap(), None);
    let _ = std::fs::remove_dir_all(&dir);
}
