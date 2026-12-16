use super::*;

#[test]
fn ac_bg_4_tooltip_fits_the_os_limit_on_a_character_boundary() {
    assert_eq!(tooltip_fit("Song — Artist"), "Song — Artist");
    let long = "ع".repeat(300);
    let cut = tooltip_fit(&long);
    assert!(cut.encode_utf16().count() <= 127, "{}", cut.len());
    assert!(cut.ends_with('…'));
    // an astral character (two UTF-16 units) is never split
    let emoji = "🎵".repeat(100);
    assert!(tooltip_fit(&emoji).encode_utf16().count() <= 127);
}

#[test]
fn ac_bg_7_linux_has_no_tray() {
    assert_eq!(
        AVAILABLE,
        cfg!(any(target_os = "windows", target_os = "macos"))
    );
}
