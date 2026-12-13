# Session: Viewer slideshow (2026-12-13)

Branch: `feat/slideshow` (worktree `ag-slideshow`). Spec: `docs/specs/slideshow.md` (AC-SS-1..7).

## What was built

- **Settings (`lucidra-core`)**: `[viewer] slideshow_interval` (2, 3, 5 default, 10, 20 s), `slideshow_shuffle` (false default), and `slideshow_transition` (`fade` default, `none`) with lenient TOML deserialization and clamping.
- **One-shot timer (`lucidra-kit/src/motion.rs`)**: `motion::once(key, wait)` sleeps once on a `sync_channel::recv_timeout` and exits immediately on subscription drop (zero polling between steps, zero lingering threads).
- **Slideshow core (`crates/lucidra-app/src/viewer/slideshow/`)**:
  - `order.rs` + `order_tests.rs`: sequential (zero-alloc) and deterministic Fisher–Yates shuffle anchored at the current photo, visiting every photo once per round and looping at the end; handles 1-photo and 10k-photo folders.
  - `state.rs`: `Slideshow` struct, `SlideFrame`, `Crossfade<Option<SlideFrame>>`, `Awake` sleep hold (reusing `lucidra_platform::awake::Awake`), timer generation tracking.
  - `update.rs` + `update_tests.rs`: start/stop, fullscreen save/restore, chrome/control idle, RTL-aware ←/→ stepping, Space pause/resume, wait-for-decode (never blank or spinner), error-skip / deleted-file handling, and stop-on-all-failed.
- **Viewer & App wiring**:
  - `Viewer::window()` preloads ±2 neighbours in slideshow order (including shuffle & wrap) and prioritizes any pending decode target at priority 0.
  - `Viewer::close()` and `Viewer::escape()` stop the slideshow; `Photo::draw` multiplies opacity by `lucidra_kit::fade::alpha()` so `Crossfade` blends smoothly over `CROSSFADE` (250 ms) with no dip to black.
  - `app/subscription.rs` subscribes to `motion::once` only when running, not paused, not waiting on decode, and `files.len() >= 2`; `State::animating()` includes `viewer.slideshow.fading(now)` only while a fade is in flight.
- **UI, Settings, Shortcuts, i18n**:
  - `view/viewer/slideshow.rs`: crossfading photo stage and floating control bar reusing `floating_toolbar`, `chrome::menu`, and `option_list::floating_item` (pause/play, previous, next, interval selector, shuffle, stop).
  - `view/viewer.rs`: enabled `Icon::Presentation` Slideshow button (F5) in the Viewer toolbar.
  - `view/settings/player_page.rs` & `settings_search.rs`: added Settings › Viewer rows (Slideshow interval, Shuffle slideshow, Slideshow transition) + search spots, sharing `setting_row` with Player settings.
  - `view/shortcuts.rs`: added Slideshow (`F5`, `Space`, `Esc`) to the Viewer's `?` shortcuts sheet.
  - `i18n/{mod,en,ar}.rs`: added EN and Arabic strings, reusing existing `v_slideshow`, `v_previous`, `v_next`, `w_play`, `w_pause`, `w_shuffle`, `fp_stop`, `secs_5`, `secs_10`.

## AC → test table

| AC | Tests |
|---|---|
| AC-SS-1 Start and stop | `viewer::slideshow::update::tests::ac_ss_1_start_stop_f5_esc_click_and_close` |
| AC-SS-2 Showing | `viewer::slideshow::update::tests::ac_ss_2_chrome_fullscreen_restore_controls_idle_and_keys` |
| AC-SS-3 Interval and order | `settings::tests::ac_ss_3_ac_ss_4_slideshow_settings_defaults_round_trip_and_lenient`, `viewer::slideshow::order::tests::ac_ss_3_sequential_order_starts_at_current_and_loops`, `viewer::slideshow::order::tests::ac_ss_3_shuffle_visits_every_photo_once_per_round_from_current`, `viewer::slideshow::update::tests::ac_ss_3_interval_shuffle_and_loop` |
| AC-SS-4 Transition | `settings::tests::ac_ss_3_ac_ss_4_slideshow_settings_defaults_round_trip_and_lenient`, `viewer::slideshow::update::tests::ac_ss_4_crossfade_reduced_motion_and_wait_for_decode` |
| AC-SS-5 Idle and power | `viewer::slideshow::update::tests::ac_ss_5_timer_sleep_hold_and_pause_idle`, `slideshow::ac_ss_5_app_animating_only_during_fade` |
| AC-SS-6 Hostile | `viewer::slideshow::order::tests::ac_ss_6_single_photo_and_10k_photos_order`, `viewer::slideshow::update::tests::ac_ss_6_hostile_single_photo_decode_error_deleted_and_all_failed` |
| AC-SS-7 Proof | `slideshow::ac_ss_7_goldens_running_with_controls`, `slideshow::ac_ss_7_golden_mid_fade`, `slideshow::ac_ss_7_shortcuts_and_strings` |

## Performance

- **Crossfade frame time** (`cargo test --release -p lucidra-app --test slideshow ac_ss_perf_crossfade_frame -- --ignored --nocapture`, 60 frames, `update + view`):
  - `p50 = 0.001 ms`, `p95 = 0.003 ms`, `max = 0.028 ms` (budget: `≤ 2.0 ms`, AC-ML-7).
- **Idle CPU between steps**: `0%` (`State::animating() == false` between fades and when paused; only a single `motion::once` channel timeout thread sleeps until the next step, and nothing runs when paused).

## Differences from spec

- **Linux sleep hold**: `lucidra_platform::awake::Awake::hold()` is reused directly as required by AC-SS-5; on Linux it currently returns `None` (existing ponytail in `crates/lucidra-platform/src/awake.rs` until D-Bus `ScreenSaver.Inhibit` is added). Windows and macOS hold sleep/screensaver normally.
- **Affected existing goldens updated**: Enabling the Viewer toolbar's Slideshow button (AC-SS-1) and adding the 3 Slideshow rows to Settings › Viewer (AC-SS-3/4) updated the Viewer toolbar, Viewer mid-motion chrome, glass styles, and Settings › Viewer goldens.
