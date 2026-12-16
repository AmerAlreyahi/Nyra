// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/toast.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::golden;

/// The window fits the line: longer text, a wider pill; Arabic is measured
/// as shaped (not by its character count).
#[test]
fn the_pill_fits_its_line() {
    let short = size("Copied");
    let long = size("Saved to C:\\Users\\me\\Pictures\\OpenCircle");
    assert!(long.width > short.width + 100.0, "{short:?} {long:?}");
    assert_eq!((short.height, long.height), (36.0, 36.0));
    let ar = size("تم النسخ");
    assert!(ar.width > 50.0 && ar.width < short.width + 40.0, "{ar:?}");
    assert_eq!(Tone::from(true), Tone::Ok);
    assert_eq!(Tone::from(false), Tone::Error);
}

/// W108: the "Exported" card, two actions after the label, English and Arabic, both themes.
#[test]
fn the_card_with_two_actions_matches_its_golden_images() {
    golden::each_theme(|theme, failed| {
        for ar in [false, true] {
            let _dir = ar.then(crate::testing::arabic);
            let (label, actions) = match ar {
                false => ("Exported · steps-1.md", ["Open", "Show in folder"]),
                true => ("تم التصدير · steps-1.md", ["فتح", "إظهار في المجلد"]),
            };
            let at = size_with_actions(label, &actions);
            let file = format!("toast-exported{}-{}", if ar { "-ar" } else { "" }, theme.id);
            let view = || {
                let pairs = actions.iter().map(|a| (*a, ())).collect();
                with_actions(label, Tone::Ok, 10.0, pairs)
            };
            failed.extend(golden::check("screens", &file, at, &[1.0], view));
        }
    });
}
