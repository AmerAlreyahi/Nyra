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

- **Crossfade `update + view` CPU time (excludes GPU/raster draw)** (`cargo test --release -p lucidra-app --test slideshow ac_ss_perf_crossfade_frame -- --ignored --nocapture`, 60 frames):
  - `p50 = 0.001 ms`, `p95 = 0.003 ms`, `max = 0.028 ms` (budget: `≤ 2.0 ms`, AC-ML-7).
- **Idle CPU between steps**: **inferred ~0 % (not measured via OS process CPU ticks)** — `State::animating() == false` between fades and when paused; only a single `motion::once` channel timeout thread blocks on `recv_timeout` until the next step, and nothing runs when paused.

## Review fixes (round 1)

| # | Finding | Commit | Test |
|---|---|---|---|
| 1 (HIGH) | Frozen current photo never refined (`Thumb → Screen` / `Preview → Screen`); draw current slot live, freeze only outgoing copy | `84ce5a4` | `viewer::slideshow::update::tests::review_ss_1_thumb_and_preview_refine_live_during_slideshow` |
| 2 (HIGH) | Mouse Back/Forward (`Msg::Go`) bypassed slideshow and drifted `index` vs `order.pos` | `9550b7c` | `viewer::slideshow::update::tests::review_ss_2_mouse_back_forward_routes_through_slideshow` |
| 3 (MED) | Uncounted `Awake` holds cancelled each other on Windows; reference-counted `HoldCount` in `lucidra-platform/src/awake.rs` (+ lazy `then` fix in `7c09793`) | `226aec5`, `7c09793` | `awake::tests::review_ss_3_counted_hold_sets_on_first_and_clears_on_last` |
| 4 (MED) | Wheel, pan, zoom keys, and trailing double-click acted during slideshow | `b6525f5` | `viewer::slideshow::update::tests::review_ss_4_no_zoom_pan_or_double_click_during_slideshow` |
| 5 (LOW) | Low-entropy shuffle seed; seeded from `std::collections::hash_map::RandomState` | `effc211` | `viewer::slideshow::state::tests::review_ss_5_shuffle_seed_has_entropy` |
| 6 (LOW) | Duplicated `SLIDESHOW_INTERVALS.contains` and Settings/control-bar setters; unified via `valid_slideshow_interval` and shared setters | `032f4bc` | `slideshow::review_ss_6_settings_shuffle_and_interval_use_shared_setters_mid_show` |
| 7 (LOW) | Slideshow branches spread across `decode.rs`, `step.rs`, `pose.rs`, `fades.rs`, `app/update.rs`; moved behind slideshow module helpers | `1cbc496`, `963453d` | `viewer::slideshow::state::tests::review_ss_7_slideshow_helpers_cover_neighbours_keys_and_visibility` |
| 8 (LOW) | Missing kit unit test for `motion::once` firing and drop cancellation | `183af05` | `motion::tests::review_ss_8_once_fires_once_and_drop_exits_thread` |
| 9 (LOW) | Document `Photo` `fade::alpha()` scaling and test opacity unchanged at rest | `7a70ad7` | `view::photo::tests::review_ss_9_photo_effective_opacity_unchanged_at_rest` |
| 10 (LOW) | Esc while interval menu is open should close menu before stopping show | `01ae82a` | `viewer::slideshow::update::tests::review_ss_10_esc_closes_interval_menu_before_stopping` |
| 11 (LOW) | Label perf as `update + view` only; update `STATUS.md`, `NEXT_SESSION.md`, and add review-fixes table | `289dd6a` | — |

## Review fixes (round 2)

| # | Finding | Commit | Test |
|---|---|---|---|
| 1 (MED) | F5 before folder listing and first decode jumped to index 0; track `pending` as `Option<PathBuf>` and anchor `order` on pending target | `a442dda` | `viewer::slideshow::update::tests::review2_ss_1_f5_before_listing_and_decode_starts_on_opened_photo` |
| 2 (MED) | With Settings › Viewer › Info on, floating control never hid; gate `info` in `viewer_held()` by `slideshow.allows_info()` | `deb5f62` | `viewer::slideshow::update::tests::review2_ss_2_controls_hide_after_idle_with_info_panel_on` |
| 3 (LOW) | Toggling shuffle from Settings while pending decode rebuilt order from old index; anchored on pending target (fix in `a442dda`) | `54680b9` | `viewer::slideshow::update::tests::review2_ss_3_shuffle_while_pending_keeps_index_and_order_in_sync` |
| 4 (LOW) | Deduplicated header/level size fallback (`Slot::image_size`) and `Photo::from_slot` / `Photo::from_ghost` constructors | `5fd4b72` | `view::photo::tests::review2_ss_4_slot_image_size_and_photo_constructors` |
| 5 (LOW) | Keyboard context menu (Menu / Shift+F10) still opened during slideshow; blocked in `app/context_menu.rs` | `ea6d2cc` | `viewer::slideshow::update::tests::review2_ss_5_keyboard_context_menu_blocked_during_slideshow` |
| 6 (LOW) | `Viewer::begin()` (new file opened mid-show) did not stop slideshow; reset slideshow and restore fullscreen in `begin()` | `4ff45eb` | `viewer::slideshow::update::tests::review2_ss_6_opening_new_file_mid_show_stops_slideshow` |
| 7 (LOW) | Label idle CPU between steps as inferred (not measured) and add round-2 table | (this commit) | — |

## Differences from spec

- **Linux sleep hold**: `lucidra_platform::awake::Awake::hold()` is reused directly as required by AC-SS-5; on Linux it currently returns `None` (existing ponytail in `crates/lucidra-platform/src/awake.rs` until D-Bus `ScreenSaver.Inhibit` is added). Windows and macOS hold sleep/screensaver normally.
- **Affected existing goldens updated**: Enabling the Viewer toolbar's Slideshow button (AC-SS-1) and adding the 3 Slideshow rows to Settings › Viewer (AC-SS-3/4) updated the Viewer toolbar, Viewer mid-motion chrome, glass styles, and Settings › Viewer goldens.
