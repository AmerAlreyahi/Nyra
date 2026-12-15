# Session 2026-12-15 — Media keys and OS now-playing panel (AC-MK-1..6)

Branch: `feat/media-keys` (worktree `.claude/worktrees/ag-mediakeys`).
Spec: `docs/specs/media-keys.md`.

## What was built

- **OS backend (`crates/lucidra-platform/src/os_media/`):**
  - `mod.rs` & `mpris.rs`: `Backend` trait (real `OsMedia` worker thread in app, fake in tests), `Event` (`Play`, `Pause`, `Toggle`, `Next`, `Previous`, `Stop`, `SeekTo(f64)`, `SeekBy(f64)`), native event-driven MPRIS 2 over `zbus` on Linux (`mpris.rs`, zero polling), `souvlaki::MediaControls` wrapped in `catch_unwind` on Windows/macOS (plus `objc2` `MPNowPlayingInfoCenter` clear on macOS unregister), and `probe_registration` with a real D-Bus round-trip on Linux. Silently disables once on Linux when no D-Bus session bus is present (`AC-MK-5`).
  - `metadata.rs`: `Metadata`, `Playback`, `Cover` (`Path` or `Bytes` with `Arc<[u8]>`), event-driven `Throttle`, OS-specific `file_url_windows` / `file_url_unix`, and `CoverFile` (unpredictably named exclusive files in a private `0o700` per-process folder, format detection for PNG/JPEG/WebP/GIF, stale-folder sweep at start, cleaned up on clear/drop).
- **Core setting (`crates/lucidra-core/src/settings.rs`):**
  - Added `Player::media_keys: bool` (default `true`, `lenient_true` deserialization).
- **App glue (`crates/lucidra-app/src/os_media/`):**
  - `state.rs`: `Controller` reading the app's single current-media state (`State::current_item`, `Player`, `Video`, and `covers::source_of`), registering lazily ONLY while `media_keys` is on and a current media exists, loading embedded covers off the UI thread via `crate::jobs::blocking`, and unregistering immediately on stop, close, quit, or toggle off.
  - `update.rs`: `to_app_message` routing OS events to existing `current::Msg::Press`, `player::Msg::Seek`, and `video::Msg::SeekDone` commands (no second play/pause path).
  - `mod.rs`: non-polling `mpsc::UnboundedReceiver` channel subscription active only while a live OS session exists.
- **App & Settings wiring:**
  - Wired `State::os_media`, `Message::OsMedia`, `Message::MediaKeys`, `Message::OsMediaHwnd` (forwarded from Win32 `HWND` in `app/helpers.rs`), unregister on every close/exit path, Settings › Player › "Media keys and system controls" (`Spot::MediaKeys`), `settings_search`, and EN + AR strings.

## Dependency justification (AGENTS rule 9, AC-MK-6)

- **Windows & macOS:** `souvlaki = "0.9"` (`0.9.3`, `default-features = false`, **License:** `MIT`, **MSRV:** 1.87 vs workspace 1.89) under `[target.'cfg(any(target_os = "windows", target_os = "macos"))'.dependencies]`.
  - **Duplicate note:** on macOS `souvlaki` pulls `core-graphics 0.25.0`, which duplicates `core-graphics 0.23.2` already in `Cargo.lock` (from `winit`).
- **Linux:** native MPRIS 2 implemented directly in `crates/lucidra-platform/src/os_media/mpris.rs` over `zbus = { version = "5", default-features = false, features = ["async-io", "blocking-api"] }` (already in `Cargo.lock` via `mundy`/`rfd`). Removing `souvlaki` on Linux also eliminated the `pollster 1.0.3` duplicate (only `pollster 0.4.0` remains).
- **Binary size delta (stripped x86-64 Linux release `lucidra`):** `34,293,400 B → 34,813,208 B` (**+519,808 B / +1.52 % / 1.015×**), well under the +2 MB flag. Windows and macOS release sizes are tracked by CI `app-build`.

## AC → Test table

| Criterion | Tests | Status |
|---|---|---|
| **AC-MK-1** | `lucidra-app`: `os_media::state::tests::ac_mk_1_registers_only_when_current_media_exists`, `ac_mk_1_and_3_events_route_to_existing_player_and_video_commands` | Pass |
| **AC-MK-2** | `lucidra-platform`: `os_media::metadata::tests::ac_mk_2_throttle_sends_metadata_on_change_and_position_at_most_once_per_second`, `ac_mk_2_and_5_cover_file_writes_private_temp_and_cleans_up_on_clear_and_drop`; `lucidra-app`: `os_media::state::tests::ac_mk_2_throttles_position_while_playing_and_silent_while_paused` | Pass |
| **AC-MK-3** | `lucidra-app`: `os_media::state::tests::ac_mk_1_and_3_events_route_to_existing_player_and_video_commands` (all OS events map to existing messages; worker thread + channel subscription) | Pass |
| **AC-MK-4** | `lucidra-core`: `settings::tests::ac_mk_4_media_keys_defaults_on_and_round_trips`; `lucidra-app`: `os_media::state::tests::ac_mk_4_and_5_setting_off_and_stop_unregister_cleanly`, `i18n::tests::*`, `settings_search::tests::*`, golden `ac_audio_8_settings_player` | Pass |
| **AC-MK-5** | `lucidra-app`: `os_media::state::tests::ac_mk_4_and_5_setting_off_and_stop_unregister_cleanly`; `lucidra-platform`: `tests/os_media.rs::ac_mk_5_os_media_worker_starts_updates_and_shuts_down_cleanly` | Pass |
| **AC-MK-6** | `lucidra-platform`: `dbus-run-session -- env LUCIDRA_REQUIRE_DBUS=1 cargo test -p lucidra-platform --test os_media` (`ac_mk_6_real_os_media_registration_smoke` PASS); cross-compile `cargo check --target x86_64-pc-windows-msvc -p lucidra-platform` PASS; `cargo check --target aarch64-apple-darwin -p lucidra-platform` PASS | Pass |

## Performance

- **Idle CPU = 0 %:** No polling timer is ever started for OS media controls. `Controller::subscription()` is `None` when no media is active or `media_keys` is off, and otherwise blocks on an unbounded channel woken only by OS media-key callbacks. While paused, `Throttle::decide` sends zero position updates.
- **UI thread:** Zero blocking calls on the UI thread — `souvlaki::MediaControls`, private cover temp-file IO, and embedded cover reads all run off the UI thread.

## Review fixes

Base merge: `65c9639` (`Merge branch 'claude/sleepy-cannon-e4uhiu' into feat/media-keys`).

| # | Finding | Fix | Commit | Test / Verification |
|---|---|---|---|---|
| 1 | HIGH (Windows): `OsMedia::start(None)` panics in souvlaki without HWND | Guard `hwnd.is_none()` on Windows, `Controller` waits for `OsMediaHwnd`, wrap every souvlaki call in `catch_unwind` and track `Backend::is_alive()` | `e0a798f` | `review_mk_1_waits_for_hwnd_when_required_then_starts_on_arrival` |
| 2 | HIGH (Windows): percent-encoded `file:///C:/...` breaks SMTC `GetFileFromPathAsync` | `file_url_windows` (`file://C:\...` unencoded) vs `file_url_unix`; retry `set_metadata` without `cover_url` if cover fails | `93b0350` | `review_mk_2_file_url_formats_windows_native_and_unix_percent_encoded` |
| 3 | HIGH (Linux): souvlaki polls every 10 ms (~100 wake-ups/s) & pulls `pollster 1.0` | Replace souvlaki on Linux with native event-driven MPRIS 2 over `zbus` (`mpris.rs`); 0 idle wake-ups / 10 s on `lucidra-os-media`, `async-io`, `zbus::Connection` | `6ac9e5d` | `review_mk_3_idle_wakeups_while_paused_over_10s` (under `dbus-run-session`) |
| 4 | HIGH (Linux): no-bus panic loop & false-green smoke test | Set `unavailable = true` once on D-Bus connect failure (no retries); `probe_registration` does a real `PlayPause` D-Bus round-trip and fails without a bus | `6ac9e5d` | `ac_mk_6_real_os_media_registration_smoke` (verified FAIL with `DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent`) |
| 5 | MED: `sync` allocates strings & clones cover `Vec<u8>` on every 60 fps tick | Add allocation-free `FastKey` short-circuit in `Controller::sync`; share cover bytes as `Arc<[u8]>` | `62cab61` | `review_mk_5_fast_key_skips_unchanged_ticks_and_shares_arc_cover` |
| 6 | MED: CI missing Linux MPRIS smoke test | Add `MPRIS smoke test (Linux)` step (`dbus-run-session` + `LUCIDRA_REQUIRE_DBUS=1`) and `dbus` package to `.github/workflows/ci.yml` | `fa11908` | Verified exact command locally |
| 7 | MED: binary size delta & Cargo.toml duplicate notes | Measured release stripped Linux delta (`34,293,400 B → 34,813,208 B`, `+519,808 B / +1.52 % / 1.015×`), recorded in `docs/perf.md` and here; documented `core-graphics 0.25` dup on macOS and `pollster 1.0` removal | `1484aff` | `cargo build --release -p lucidra-app --bin lucidra` before/after |
| 8 | MED (macOS): stale `MPNowPlayingInfoCenter` after unregister | Clear `MPNowPlayingInfoCenter.defaultCenter.nowPlayingInfo = nil` via `objc2` on unregister/shutdown (**unverified at runtime: no Mac here**, cross-compiled clean) | `314cc9d` | `cargo check --target aarch64-apple-darwin -p lucidra-platform` |
| 9 | MED: app-level tests (`MediaKeys(false)`, quit, `step`, `Msg::Cover`, `OsMediaHwnd`) | Added 5 app-level tests; caught and fixed quit re-registration bug via `Controller::shutdown()` | `03d10bf` | `review_mk_9_*` (5 tests in `os_media::state::tests`) |
| 10 | MED: unspec'd "System" card on Settings › Player | Moved "Media keys and system controls" into existing Player/Audio section; regenerated & visually inspected all 4 `shell-settings-player-*` goldens | `6939563` | `ac_audio_8_settings_player` |
| 11 | LOW: temp cover files hardening | Private `0o700` per-process folder, 128-bit unpredictable names, `create_new(true)` on all OSes, magic-byte ext (PNG/JPEG/WebP/GIF), stale dead-PID sweep at start | `1fa2da5` | `review_mk_11_temp_cover_uses_private_folder_format_ext_and_sweeps_stale` |
| 12 | LOW: duplicated static-slot receiver | Extracted `jobs::Slot<T>` and wired `os_media` to use it | `13ef746` | `review_mk_12_slot_install_take_clear_respects_generation` |
| 13 | LOW: backend drop, `cfg(test)`, search order, all close paths | Drop live `backend` + clear receiver on unregister; gate `custom_backend` under `#[cfg(test)]`; move `Spot::MediaKeys` to page order; unregister on all close/exit paths | `e03a180` | `review_mk_13_unregister_drops_live_backend_and_ends_subscription`, `review_mk_13_close_without_window_id_unregisters` |
| 14 | Docs: review fixes table | Added this table and verified full workspace gate + cross-checks | `0c9df7b` | Full gate |

## Review fixes (round 2)

| # | Finding | Fix | Commit | Test / Verification |
|---|---|---|---|---|
| 1 | HIGH (Windows): `if hwnd.is_none() { return None; }` fails `clippy::question_mark` | Use `let _ = hwnd?;` | `61222cc` | `cargo clippy --target x86_64-pc-windows-msvc -p lucidra-platform --all-targets -- -D warnings` |
| 2 | MED (Linux): NUL bytes in metadata drop MPRIS connection | Sanitize control chars + cap fields to 1 KB on char boundary in `mpris.rs`; propagate emit errors and bounded-retry reconnect (max 3) in `linux_worker` | `1e96398` | `review2_mk_2_nul_and_long_metadata_stay_registered_and_readable` |
| 3 | MED (Linux): second instance steals bus name (zbus 5 default flags allow replacement) | `.allow_name_replacements(false).replace_existing_names(false)` + unique fallback name | `0d97732` | `review2_mk_3_two_sessions_get_distinct_bus_names_both_alive` |
| 4 | MED (Linux): MPRIS spec `Seeked` signal + `Position` `emits_changed_signal = "false"` | Marked `Position` `emits_changed_signal = "false"`, added `Seeked(i64)` signal emitted on position jumps (seek, A-B loop, track restart) | `15592dc` | `review2_mk_4_seek_jump_emits_mpris_seeked_signal` |
| 5 | MED (Linux): `zbus` `Builder::session()` spawns `blocking-1` thread (2 wake-ups/s) | Connect Unix socket directly via `std::os::unix::net::UnixStream` (`DBUS_SESSION_BUS_ADDRESS` / `$XDG_RUNTIME_DIR/bus`) + `Builder::async_io_unix_stream`; measured **0** wake-ups across **all** non-test threads over 10 s paused and 10 s after unregister (no `blocking-1` thread created); updated `docs/perf.md` | `9947b5f` | `review_mk_3_idle_wakeups_while_paused_over_10s` (under `dbus-run-session`) |
| 6 | LOW (Win/macOS): souvlaki failure/panic leaves worker alive with `unavailable = true` | Exit `souvlaki_worker` on failure/panic so `is_alive()` turns `false`; cap controller restarts to at most once per media change | `7e59b91` | `review2_mk_6_dead_backend_restarts_at_most_once_per_media_change` |
| 7 | LOW (Win/macOS): text-only fallback leaves previous thumbnail | Extracted `push_metadata_with_fallback`: sends empty `Metadata::default()` to clear previous thumbnail before retrying text-only | `ff80643` | `review2_mk_7_text_only_fallback_clears_previous_thumbnail_then_sends_text` |
| 8 | LOW: `OsMedia::drop` joined worker on UI thread | `Drop` sends `Cmd::Shutdown` and detaches without joining; `Backend::shutdown_bounded` joins with 250 ms deadline at app exit only | `def1535` | `review2_mk_8_drop_detaches_without_blocking_and_shutdown_respects_deadline` |
| 9 | LOW (Linux): static `mpris:trackid` | Increment `/org/lucidra/track/<n>` per track identity and ignore `SetPosition` for stale track IDs | `047bc17` | `review2_mk_9_track_id_increments_and_set_position_ignores_stale_track_id` |
| 10 | LOW: `review_mk_13` touched real host D-Bus during `cargo test` | Switched `review_mk_13` to `set_backend_factory` with `FakeBackend` | `e58b6c2` | `review_mk_13_unregister_drops_live_backend_and_ends_subscription` |
| 11 | LOW: Settings › Player "Audio" card also controls films | Documented placement difference in `docs/specs/media-keys.md` | `4b2fca8` | Spec updated |
| 12 | Docs: round-2 table + STATUS + NEXT_SESSION | Updated session note, `docs/STATUS.md`, `docs/NEXT_SESSION.md` + full gate + Windows/macOS clippy | `5512e6f` | Full gate + cross-clippy |

## Review fixes (round 3)

| # | Finding | Fix | Commit | Test / Verification |
|---|---|---|---|---|
| 1 | HIGH: merge `claude/sleepy-cannon-e4uhiu` (duplicate macOS dep tables in `lucidra-platform/Cargo.toml`) | Merged `claude/sleepy-cannon-e4uhiu`, unified `[target.'cfg(target_os = "macos")'.dependencies]` into one table, resolved `Cargo.lock`, `i18n/mod.rs`, `docs/perf.md` | `e6e1523` | `cargo metadata --format-version 1`, full clippy on Linux/Win/macOS |
| 2 | MED: `review2_mk_2/3/4/9` lib tests connected to live host bus & missed CI REQUIRE | Moved all 4 tests into `crates/lucidra-platform/tests/os_media.rs` behind private `dbus-run-session` / `LUCIDRA_REQUIRE_DBUS=1` guard | `b2ce841` | `dbus-run-session -- env LUCIDRA_REQUIRE_DBUS=1 cargo test -p lucidra-platform --test os_media` |
| 3 | LOW (Windows): `SetThumbnail` only runs when a URL is given | Cached 1×1 transparent PNG (`blank_cover_url()`) in the private `0o700` cover folder for cover-load fallback | `5c6476e` | `review2_mk_7_and_review3_mk_3_fallback_replaces_failed_cover_with_blank_png_url` |
| 4 | LOW (Linux): play → pause emitted spurious `Seeked` | Compare paused position against projected playing position (`prev + elapsed`) with 1 s tolerance | `d77cea8` | `review3_mk_4_play_to_pause_emits_no_seeked_while_paused_seek_emits_seeked` |
| 5 | LOW: identical tags / repeat-one reused `mpris:trackid` | Added monotonic `Metadata::play_seq` bumped in `Controller` on every new item or restart (and fallback restart detection in `mpris.rs`) | `b8af635` | `review3_mk_5_identical_tags_and_repeat_one_bump_play_seq`, `review3_mk_5_mpris_uses_play_seq_for_identical_tags` |
| 6 | Docs: round-3 table | Added this table and verified full gate + Windows/macOS clippy | (this commit) | Full gate |

## Differences / ponytail notes

- Video frame thumbnails are not yet passed as OS panel artwork (`os_media/state.rs` `ponytail:` note: wire when the video thumbnail cache exposes a file path per video).
- Windows SMTC and macOS `MPNowPlayingInfoCenter` (including the `objc2` `nowPlayingInfo` clear) were cross-compiled cleanly (`x86_64-pc-windows-msvc` and `aarch64-apple-darwin`) and are **unverified at runtime** here (no Windows/macOS host; verify on CI / owner machines).
