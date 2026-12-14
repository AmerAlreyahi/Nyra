# Session 2026-12-15 — Media keys and OS now-playing panel (AC-MK-1..6)

Branch: `feat/media-keys` (worktree `.claude/worktrees/ag-mediakeys`).
Spec: `docs/specs/media-keys.md`.

## What was built

- **OS backend (`crates/lucidra-platform/src/os_media/`):**
  - `mod.rs`: `Backend` trait (real `OsMedia` worker thread in app, fake in tests), `Event` (`Play`, `Pause`, `Toggle`, `Next`, `Previous`, `Stop`, `SeekTo(f64)`, `SeekBy(f64)`), `OsMedia::start` wrapping `souvlaki::MediaControls` on a dedicated worker thread (`lucidra-os-media`), and `probe_registration` for the real-backend smoke test. Silently disables on Linux when no D-Bus session bus is present (`AC-MK-5`).
  - `metadata.rs`: `Metadata`, `Playback`, `Cover` (`Path` or `Bytes`), event-driven `Throttle` (metadata on change, playback on state change / seek jump / at most once per 1 s while playing, zero polling while paused), and `CoverFile` (private `0o600` temp file on Unix, cleaned up on clear/drop).
- **Core setting (`crates/lucidra-core/src/settings.rs`):**
  - Added `Player::media_keys: bool` (default `true`, `lenient_true` deserialization).
- **App glue (`crates/lucidra-app/src/os_media/`):**
  - `state.rs`: `Controller` reading the app's single current-media state (`State::current_item`, `Player`, `Video`, and `covers::source_of`), registering lazily ONLY while `media_keys` is on and a current media exists, loading embedded covers off the UI thread via `crate::jobs::blocking`, and unregistering immediately on stop, close, quit, or toggle off.
  - `update.rs`: `to_app_message` routing OS events to existing `current::Msg::Press`, `player::Msg::Seek`, and `video::Msg::SeekDone` commands (no second play/pause path).
  - `mod.rs`: non-polling `mpsc::UnboundedReceiver` channel subscription active only while a live OS session exists.
- **App & Settings wiring:**
  - Wired `State::os_media`, `Message::OsMedia`, `Message::MediaKeys`, `Message::OsMediaHwnd` (forwarded from Win32 `HWND` in `app/helpers.rs`), `title_bar::close` unregister, Settings › Player › System › "Media keys and system controls" (`Spot::MediaKeys`), `settings_search`, and EN + AR strings.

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

## Differences / ponytail notes

- Video frame thumbnails are not yet passed as OS panel artwork (`os_media/state.rs` `ponytail:` note: wire when the video thumbnail cache exposes a file path per video).
- Windows SMTC and macOS `MPNowPlayingInfoCenter` were cross-compiled cleanly (`x86_64-pc-windows-msvc` and `aarch64-apple-darwin`) and await live OS runtime verification on CI / owner machines.
