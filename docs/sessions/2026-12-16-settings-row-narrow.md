# 2026-12-16 — Settings rows at the minimum window

**Bug.** Settings › General at 720 x 480 (`Window::MIN`): each `setting_row` drew only its control; the
title and description column (width Fill) collapsed to 0 px next to the 300 px control (CONTROL_COLUMN).

**Fix (layout only, no restyle).** `lucidra_kit::side_or_under(start, end, gap, floor)`: side by side
(start fills, end keeps its width, both centred across) while the start keeps `floor` px; else the end
goes under the start, `gap` px down, at the start side (mirrored in RTL). `setting_row` uses it with
gap 16 and floor 160 (`ROW_TEXT_MIN`). All six `setting_row` callers get it.

**Verified.** Kit tests `side_or_under_tests.rs`; shell goldens
`shell-settings-general-720x480-{daylight,sapphire}-{ltr,rtl}@1x.png` rendered before (control only,
empty text column) and after (title, description, control under them) and looked at; full gate run
locally (fmt, clippy -D warnings, cargo test --workspace).
