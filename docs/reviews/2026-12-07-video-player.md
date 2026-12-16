# Video player review and breaker findings (2026-12-07)

Change under review: `b82d790..c5ba0da` (branch `claude/sleepy-cannon-e4uhiu`). Reviewer verdict:
**fix first** (1 blocker, 10 should-fix, 10 nits). Breaker: 3 high, 4 medium, 4 low (Xvfb +
lavapipe, release build of `0c57805`). Fixed in `20e1da2..` (see the commits below); every fix has
a test that fails without it (TST-01), named after the finding.

Commits: `20e1da2` engine (frames, on_load hook, beacons, caps, live gate, optional symbols, own
paths) · `2afd725` scrubber release · `0792b41` app (hand-over, resume, state, CPU renderer, menus,
self-test) · `4438ee9` packaging · `f7d7140` malloc arenas · the next commit: menus in the kit's one scroll area.

## Blocker and high

| Finding | Fix | Test |
|---|---|---|
| **Review blocker / breaker 2: a reopened film shows the old film's frozen frame** (`Pipeline.seen` outlives the engine; a new `Frames` restarts `seq`) | `Frames` has a process-unique id; the surface keeps a `Seen { frames, seq }` and `take_new` gives a new `Frames`' front at once (`lucidra-player/src/video.rs`, `view/surface.rs`) | `video::tests::blocker_reopen_shows_no_old_frame`; checked on Xvfb: 0.7 s after reopening, the new film's frame 16 shows (old film was at 0:35) |
| Review should-fix: frames of the replaced file show after `load()` (`blank()` before the async `loadfile`); breaker 2's second path (old size kept, a resize re-renders the old frame) | `Frames::begin_load` (under the front lock): black stage, video size reset, `publish` refuses until `Frames::loaded` at the new file's `FILE_LOADED`, which re-renders the current frame | `video::tests::review_frames_of_the_replaced_file_are_not_published_while_loading` |
| **Breaker 1: resume position lost when the chrome is hidden** (positions only while the chrome shows) | `want_position(self.shown)`: about one position a second whenever the Player shows (no drawing then); Esc, Back, window close and Retry save the real place | app `video::tests::breaker1_hands_off_viewing_saves_the_place`; checked on Xvfb: hands-off 35 s, Esc → `at = 35.033` |
| **Breaker 3: music opened / dropped over a film plays both**; an image dropped opens the Viewer behind the Player; a subtitle dropped while loading is lost | The newest open wins: music (Ctrl+O, command line, drop) or an image closes the Player first (place saved), then opens as before; a subtitle before the load is queued and added at `Loaded` | app `tests::breaker3_music_opened_or_dropped_over_a_film_closes_the_player`, `tests::breaker3_an_image_dropped_on_a_film_shows_in_the_viewer`, `video::tests::breaker3_a_subtitle_dropped_while_loading_is_added_after_load` |
| Review should-fix: a film in a multi-file Ctrl+O drops the images and music silently (unmarked) | Kept (the Player covers the window; music behind it would be double audio), marked `// ponytail:` in `app.rs::open_paths`, listed in the spec | — (documented shortcut) |

## Medium

| Finding | Fix | Test |
|---|---|---|
| **Breaker 4: a playlist / EDL named like media makes a network request**; a playlist of a local file leaves the Player stuck (`Loaded` never arrives) | `access-references=no` on the video **and** the audio engine: such a file fails with mpv's message (error card) | `tests/video.rs::breaker4_a_playlist_named_like_a_film_makes_no_request_and_fails` (remote, EDL, local playlist; local listener sees 0 connections), `tests/engine.rs::breaker4_a_playlist_named_like_music_makes_no_network_request` |
| **Breaker 5: no picture on the CPU renderer** (tiny-skia cannot run the shader) | The CPU renderer is detected (`--tiny-skia`, or frames published and the shader pipeline never made); the newest frame becomes an `image::Handle` at most every 80 ms (ponytail), a skipped one drawn on pause / end | app `video::tests::breaker5_frames_become_images_on_the_cpu_renderer`; checked on Xvfb `--tiny-skia`: picture shows and follows |
| **Breaker 6: subtitle menu cannot scroll**; 1000 matching subtitles delay the first frame 4.2 s | Menus scroll under the top bar (`option_list::floating_menu_scrolling`, the kit's one scroll area); `sub-auto=no`, mpv's `on_load` hook finds `film.srt` / `film.*.srt` beside the film and in `Subs/` / `subs/`: regular files, text ≤ 16 MB, picture ≤ 256 MB, sorted, at most 32 (ponytail) | golden `player-subtitles-long-*` (`tests/video.rs::breaker6_a_long_subtitle_menu_scrolls`); `tests/video.rs::breaker6_many_subtitles_are_capped_and_do_not_delay_the_first_frame` (32 tracks, loaded in 44 ms; failed at > 1.5 s before); `mpv::video::tests::ac_video_7_subtitles_*` (Arabic and non-UTF-8 names) |
| **Breaker 7 / review: RSS climbs over repeated films** (glibc arenas; "282 MB" was wrongly attributed) | `mallopt(M_ARENA_MAX, 4)` at start (Linux glibc) and `malloc_trim(0)` when an engine is freed | measured (`docs/perf.md` "Video player — review fixes"): 50 cycles 273 → 80 MB flat; no unit test (a measurement) |
| **Breaker 8: Esc during load does not cancel; engines pile up** (2.6 GB, 70 threads) | A dropped engine sends `stop` at once; at most 2 engines alive (a new one waits on its worker for an older reaper, 10 s, then the error card); the 100 MB subtitle is no longer loaded (cap) | `mpv::video::tests::breaker8_engine_pile_up_is_bounded`; measured: 10 rapid cycles with a 100 MB `.srt`: peak 3.19 GB / 46 threads left → 256 MB / 1 thread |

## Low

| Finding | Fix | Test |
|---|---|---|
| Breaker 9: `--self-test-video` fails past ~60 s; a folder plays as a playlist | After the first frame a film over 30 s jumps to 5 s before its end; both self-tests refuse a non-regular file | `main.rs` `tests::breaker9_the_video_self_test_finishes_any_length_and_refuses_a_folder` |
| Breaker 10: audio-only file → black stage; a FIFO stays loading forever | Audio-only (tracks known, none video) → error card ("the file has no video track (audio only)"), sound stopped; the `on_load` hook refuses a non-regular file (pipe, folder, device) at once with a message, pointing mpv at nothing (no open) | app `video::tests::breaker10_an_audio_only_file_shows_the_error_card`; `tests/video.rs::breaker10_a_fifo_a_folder_and_a_typescript_ts_are_refused` |
| Breaker 11 / review: Windows lossy path matching (events named mpv's lossy path, the app's did not match) | Every event names the caller's own `PathBuf` (kept in `Asked`), both engines | `tests/video.rs::breaker11_a_lossy_windows_name_fails_under_its_own_path` (Windows only; skips without libmpv — not run here) |

## Review should-fix

| Finding | Fix | Test |
|---|---|---|
| Esc / Enter before the resume card shows loses the saved place | `resume_shown()` (loaded, no error): Enter, Resume, Start over act only then; Esc closes before it (place kept) | `video::tests::review_esc_and_enter_before_the_resume_card_shows_keep_the_place` |
| After the end, seeking back still counts as ended | `seek_to` (keys, scrubber, wheel) and a frame back clear `ended` | `video::tests::review_a_seek_after_the_end_clears_ended` |
| Video volume / mute never reach the music engine | `app.rs::video_msg` tells `player.sync_volume` when they change | `tests::review_video_volume_and_mute_reach_the_music_engine` |
| Scrub release outside the window → stuck scrubbing | The rail keeps the drag's last time; a release without a position ends there | `lucidra-kit` `scrubber::tests::review_a_drag_released_outside_the_window_still_ends` |
| The chrome hides while a dialog is open | `Video::dialog` (set by the app after every update) holds the chrome; its clock restarts when the dialog closes | `tests::review_the_chrome_stays_while_a_dialog_is_open` |
| Wheel over the stage does not seek (AC-VIDEO-4) | `Msg::Wheel` from the global listener when no widget took it: 5 s a notch, Ctrl (or Cmd) 1 s, touchpad pixels add up (40 px a notch), up = forward, never mirrored | `video::tests::review_the_wheel_over_the_stage_seeks` |

## Nits

| Finding | Fix | Test |
|---|---|---|
| Paused `time-pos` observer emits while unwanted | Emitted only when positions are wanted | `tests/video.rs::ac_video_4_6_8_*` (now asks for positions) |
| sws conversion while minimised | A frame not taken for 250 ms → renders at 2 × 2, not published (mpv still gets every frame rendered) | code; perf note |
| Frame buffers never shrink | `Frame::reserve` shrinks when capacity > 2 × the need | `video::tests::review_frame_buffers_shrink_when_the_size_drops` |
| Reaper spawn failure leaks | `Reap` value does the work in its `Drop`: on the reaper thread, or inline if the thread cannot be made | code |
| Refused `Awake` hold retried per message | Not asked again until playback stops and starts | `video::tests::review_the_sleep_hold_is_released_on_end_error_and_close` (also the release on end / error / close gap) |
| `.ts` (TypeScript) | Kept registered (MPEG-TS recordings); the `on_load` hook opens a `.ts` only with 0x47 sync bytes 188 apart, else the card says "not an MPEG transport stream" | `breaker10_a_fifo_a_folder_and_a_typescript_ts_are_refused` |
| `.desktop` Categories | `AudioVideo;Video;Player;` added | `tests/associations.rs` |
| Resume key collisions for non-UTF-8 names | `raw:` + hex bytes when the path is not Unicode | `video::tests::review_resume_keys_are_lossless` |
| Error card has no primary action | Listed as a difference (Retry stays Quiet as in the design; its accent action was "Open with system player", out of scope 7) | spec difference 8 |
| ADR 0012 TooOld vs whole-library load; `free_node_contents` unused | The render API, hooks and `mpv_set_property` are optional (`Lib::video`): missing → video says `TooOld`, music still plays; `free_node_contents` dropped; ADR amended | code; ADR 0012 "Amendments" |
| Test gaps | `hwdec_value` (`ac_video_12_hwdec_maps_to_copy_back_or_off`), no video default in Inno (`ac_video_1_inno_setup_never_makes_lucidra_a_video_default`), hold released on end / error / close | as named |

## Re-review and CI run 47751235594 (pushed `622fa62`; red on Windows and macOS)

Fixed in `70fe562` (engine, tests) and `4e54a5b` (app). Clippy now also runs locally for
`--target x86_64-pc-windows-msvc` and `aarch64-apple-darwin` on the crates that type-check
cross (player, kit, platform, core; media / app need the target's C toolchain for libjpeg-turbo).

| Finding | Fix | Test |
|---|---|---|
| HIGH: on a case-insensitive FS each subtitle in `Subs/` was listed twice (`Subs` and `subs` both read; macOS gate) | The film's folder is read once; its `Subs` folders come from that listing in any case (`subs`, `SUBS`); the film's name matches in any case, as `sub-auto` did | `mpv::video::tests::rereview1_subtitle_folders_and_names_match_in_any_case_and_once` (fails before: `SUBS/` and `Film.en.srt` not found) |
| HIGH: the non-UTF-8 subtitle test fails on APFS (os error 92) | `#[cfg(all(unix, not(target_os = "macos")))]` | — |
| HIGH: `let mut refused` pushed only under `cfg(unix)` → `unused_mut` broke the Windows build of `tests/video.rs`, hiding every Windows video test (breaker11 included) | The FIFO is an `Option` chained onto the list; no `mut` | `cargo clippy --target x86_64-pc-windows-msvc -p lucidra-player --all-targets -D warnings` clean |
| MEDIUM: `cpu_renderer` took a GPU machine whose window had not drawn for the CPU renderer, for good | Decided from what drew: the shader widget drawn twice (a frame presented) and no pipeline made; the surface stays under the image on the CPU path, so a pipeline made later switches back | `view::surface::tests::rereview4_cpu_renderer_from_what_drew_and_recovers` |
| LOW: after 2 × 2 renders (minimised) a paused frame was never re-rendered | `Frames::mark_unseen`; the first take signals `resized` | `video::tests::rereview5_the_first_take_after_unseen_renders_re_renders` |
| LOW: `hook_continue` not panic-safe; `hook_add` unchecked | A `Continue` guard continues the hook in its `Drop`; `hook_add` is checked before the render context exists, a failure refuses the engine (`Error::Init("on_load hook: …")`) | code (an mpv refusing a hook cannot be produced in a test) |
| LOW: `cpu_frame` allocated per copy and converted under the front lock | The last image's bytes are reused when nothing else holds them (`Bytes::try_into_mut`); only the row copy is under the lock; the remaining UI-thread copy is spec difference 18 | `breaker5_frames_become_images_on_the_cpu_renderer` (same buffer pointer on the next frame) |
| LOW: `.ts` with 192-byte packets refused | 188 or 192 bytes between sync bytes | `mpv::video::tests::rereview8_transport_streams_with_188_and_192_byte_packets` |
| Nit: doc comments on the wrong items (`NO_PICTURE`, `CPU_FRAME_EVERY`) | Moved | — |
| Nit: breaker8 tested only `Live`, not `VideoMpv::new` | Added a real-engine test: with two engines alive a third waits, and is made once one is freed | `tests/video.rs::breaker8_a_new_engine_waits_for_a_closing_one` |
