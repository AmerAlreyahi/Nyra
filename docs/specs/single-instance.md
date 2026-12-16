# Feature spec: single instance (SI)

- Status: built on `feat/single-instance-media-folders` (not pushed); review and breaker next.
- Source: owner decision 2026-12-12 (option A; option C "open in new window" later). PLAN.md §3,
  §5 Phase 3. Decision: **ADR 0015**. No design board: there is no UI (the running window comes
  to the front and opens what was asked).
- Code: `crates/lucidra-platform/src/instance.rs`, `crates/lucidra-app/src/main.rs`,
  `crates/lucidra-app/src/instance.rs`, `app.rs` (`Message::Forwarded`, `State::forwarded`),
  `crates/lucidra-core/src/paths.rs` (`instance_dir`).

## Acceptance criteria

- **AC-SI-1 Forward.** Given Lucidra runs on a library, when it is launched again (double-click,
  "Open with", `lucidra <file|folder>`), then the second process hands its paths to the running
  one and exits 0 before it makes a window (no window flash, no "library in use" notice), within
  the forward timeout (normally a few ms).
- **AC-SI-2 Races.** Given two (or more) launches start at the same moment with nothing running,
  then exactly one becomes the running instance; the others forward to it (or, if it is not
  listening within the timeout, start on their own with the library-in-use fallback).
- **AC-SI-3 Stale.** Given the running Lucidra crashed (its socket file left behind), when Lucidra
  starts, then it runs normally (the OS released the lock; the stale socket is replaced).
- **AC-SI-4 Busy.** Given the running instance does not answer (stuck), when a second launch
  waits 1.5 s, then it starts on its own (the library's lock then says the catalog is in use).
  The running app answers from its listener thread, never the UI thread: a busy window does not
  delay a second launch.
- **AC-SI-5 Local, this user only.** No network listener. Unix: a domain socket `0600` in a `0700`
  per-user folder (`$XDG_RUNTIME_DIR/lucidra`, else the cache folder; macOS
  `~/Library/Caches/lucidra`). Windows: a named pipe whose DACL lets only this user's SID and
  SYSTEM in, remote clients refused, first-instance only.
- **AC-SI-6 Names.** Paths with spaces, Arabic, and (Unix) non-UTF-8 bytes arrive byte-for-byte; a
  relative path arrives absolute.
- **AC-SI-7 Hostile input.** A message with a wrong magic, an over-cap count (> 4096) or length
  (> 64 KiB), a message over 1 MiB in all, a folder flag other than 0/1, an empty, NUL-holding or
  relative path, or any truncation is an error, never a panic or an unbounded allocation. One
  500 ms deadline covers a whole exchange, and the paths open only when the sender's commit byte
  arrives (a launch that gave up is never also opened by the running one).
- **AC-SI-8 Not for self-tests.** `--self-test-*`, `--version`, `--help` never forward; with the
  library off (`--no-settings` without `LUCIDRA_DATA_DIR`) there is no check.
- **AC-SI-9 What opens.** The running window un-minimises and takes the focus, then opens the paths
  as `lucidra <path>` would on a cold start: a folder in the Viewer (its first image); files as
  `open_paths` (images → Viewer, a film → Player, music → player with one media at a time: a film
  closes first). An open dialog or menu closes first. No paths: it only comes to the front. A
  cold start opens the same set (`State::forwarded`), and the Linux desktop entry takes `%F`, so a
  multi-selection is one launch.
- **AC-SI-10 Cheap.** The check costs ≈ 1 ms or less when nothing runs (a folder, a lock, a bind);
  cold start does not regress (PLAN.md §2: ≤ 300 ms).

## Out of scope / known limits (ADR 0015)

1. macOS Finder's "open documents" Apple event to a running app (winit drops it): ponytail.
2. Wayland activation tokens (the window may only ask for attention).
3. Option C: open in a new window.
4. Several folders forwarded at once: the first opens (the command line's rule).
5. Once the window starts closing nothing is answered (a launch then starts on its own).

## AC → tests

| AC | Tests |
|---|---|
| AC-SI-1 | platform `instance::tests::ac_si_1_the_second_launch_forwards_to_the_first_and_the_first_gets_the_paths`, `ac_si_1_two_processes_the_second_hands_over_and_exits` (two processes); app `tests/instance.rs::ac_si_1_a_second_launch_forwards_files_and_folders_and_exits_without_a_window` (the real binary, no display) |
| AC-SI-2 | `instance::tests::ac_si_2_two_launches_racing_make_exactly_one_running_instance` (8 at once) |
| AC-SI-3 | `instance::tests::ac_si_3_after_the_running_one_is_gone_the_next_launch_runs` |
| AC-SI-4 | `instance::tests::ac_si_4_a_running_one_that_does_not_answer_lets_the_launch_start_after_the_timeout` |
| AC-SI-5 | `instance::tests::ac_si_5_the_socket_and_its_folder_are_this_users_only`, `review_1_…` (a pre-existing 0755 folder, a link) (Unix); Windows (CI): `review_blocker_the_pipe_is_this_users_and_systems_only`, `review_blocker_the_first_pipe_instance_flag_keeps_squatters_out`, `breaker_b2_a_pipe_instance_exists_between_every_two_connections` |
| AC-SI-6 | `instance::tests::ac_si_6_a_message_round_trips_names_with_spaces_and_arabic`, `ac_si_6_non_utf8_names_go_across_whole`; the relative path in `tests/instance.rs::ac_si_1_…` |
| AC-SI-7 | `instance::tests::ac_si_7_hostile_messages_are_errors_never_panics` (every truncation), `breaker_b11_…`, `review_nit_a_message_is_capped_in_all_…`, `breaker_b3_…` |
| AC-SI-8 | `tests/instance.rs::ac_si_8_the_self_tests_never_forward` |
| AC-SI-9 | `app::tests::ac_si_9_forwarded_paths_open_as_the_command_line_opens_them`, `breaker_b4_a_cold_start_opens_what_a_forward_opens` |
| AC-SI-10 | `instance::tests::ac_si_10_the_check_is_cheap_when_nothing_runs` (100 ms ceiling, debug); `PERF instance_check_ms` (`--measure-startup` with `LUCIDRA_DATA_DIR`); numbers in `docs/perf.md` |

## Manual test (owner, Windows 11 and Ubuntu)

1. Start Lucidra. Minimise it.
2. In Explorer / Files, double-click a photo associated with Lucidra (or run
   `lucidra "C:\path\to\photo.jpg"`): no second window; the running one comes up showing the photo.
3. Run `lucidra` with no argument: the running window comes to the front, nothing else happens.
4. Right-click a video › Open with › Lucidra while music plays: the music stops, the video plays.
5. Kill Lucidra from the Task Manager / `kill -9`, start it again: it starts normally.
