# 0015 — Single instance: a second launch hands its paths to the running one

- Status: proposed by the builder 2026-12-12 (owner chose **option A**; option C later). PLAN.md
  §3 ("Single-instance: opening a second file while Lucidra runs forwards the path to the running
  instance"), §5 Phase 3.
- Code: `crates/lucidra-platform/src/instance.rs` (lock, endpoint, message),
  `crates/lucidra-app/src/main.rs` (the claim before anything is made),
  `crates/lucidra-app/src/instance.rs` and `app.rs` (`Message::Forwarded`, `State::forwarded`).
  Spec: `docs/specs/single-instance.md`.

## Context

Double-clicking a photo, "Open with Lucidra" or `lucidra <path>` while Lucidra runs started a
second process: a second window, and its library said "The library is open in another Lucidra
window" (ADR 0013's `library.lock`, `Event::InUse`). The owner's options were (A) forward to the
running window, (B) allow many windows on one library, (C) "open in new window" as an explicit
choice. The owner chose A now; C stays possible later.

## Decision

1. **Who runs: a lock file** (`File::try_lock`, std since Rust 1.89 = our MSRV), held for the
   process's life. The OS drops it when the process dies, so a crash leaves nothing stale; of two
   launches racing, exactly one gets it. The one that holds it removes a socket file left by a
   crash and listens; the others are second launches.
2. **The channel is local only, never a network listener:**
   - Unix (Linux, macOS): a Unix domain socket `lucidra-<key>.sock` next to `lucidra-<key>.lock` in
     a per-user folder — `$XDG_RUNTIME_DIR/lucidra` on Linux (else Lucidra's cache folder),
     `~/Library/Caches/lucidra` on macOS — made `0700`; the socket is `0600`.
   - Windows: a named pipe `\\.\pipe\lucidra-<key>` with a DACL for this user's SID and SYSTEM
     only, `PIPE_REJECT_REMOTE_CLIENTS`, and `FILE_FLAG_FIRST_PIPE_INSTANCE` (a pipe someone else
     made first under that name is never served on: the launch then runs on its own). The lock
     file is in `%LOCALAPPDATA%\lucidra`. The second launch lets the running one take the
     foreground (`AllowSetForegroundWindow` with the pipe server's pid).
3. **The key** is an FNV-1a hash of the library's data folder (`LUCIDRA_DATA_DIR` respected):
   a test or perf run with its own data folder never talks to the user's Lucidra, and two
   libraries can run side by side.
4. **The message:** `LUCIDRA1`, a count, then per path a folder flag and its bytes (Unix: the OS
   bytes, so non-UTF-8 names survive; Windows: UTF-16). Capped at 4096 paths of 64 KiB each; a
   wrong magic, an over-cap count or length and every truncation are errors, never panics. The
   second launch stats each path (folder or not) and makes it absolute (its working directory is
   not the running one's).
5. **The answer** `OK` comes from the running instance's listener thread after the paths are in
   the app's channel — never from the UI thread, so a busy window never holds the second
   process. The second launch waits at most **1.5 s**; then it starts on its own and the library
   lock says the catalog is in use (the existing fallback).
6. **The running app** brings its window to the front (un-minimise, focus) and opens the paths as
   the command line would on a cold start: a folder in the Viewer (its first image), files through
   `open_paths` (images → Viewer, a film → Player, music → player, one media at a time). An open
   dialog or menu closes first. No paths: the window only comes to the front.
7. **Not for:** `--self-test-*`, `--version`, `--help`, and runs with the library off
   (`--no-settings` without `LUCIDRA_DATA_DIR`, i.e. `--measure-startup` on the default data).
   `--measure-startup` with a named data folder prints `PERF instance_check_ms`.
8. **No dependency.** std's `UnixListener` / `UnixStream`, std's `File` for the pipe's client and
   for a pipe handle once connected; `windows-sys` 0.52 (already in the tree) gains the features
   `Win32_System_Pipes`, `Win32_Storage_FileSystem`, `Win32_Security(_Authorization)`,
   `Win32_System_IO` and `Win32_System_Threading` (declarations only: no new crate, no size).
   PLAN.md named `interprocess`; it is not needed for this (it would add a crate and its own
   abstractions for ~250 lines of std + Win32).

## Options considered

- *`interprocess` crate* (PLAN.md §3): local sockets on all three OS. Rejected: a new dependency
  for what std plus the `windows-sys` already built does; its Windows pipes default to a
  world-readable DACL unless configured.
- *A TCP port on 127.0.0.1:* reachable by every user on the machine and by anything that can
  reach loopback. Rejected (AGENTS rule 4: no listener).
- *D-Bus (`org.freedesktop.Application`) / Apple events only:* per platform and heavier; D-Bus is
  not on every Linux desktop. macOS's "open documents" Apple event is still wanted (below).
- *The library lock alone:* that is what we had (a second window that cannot use the library).

## Consequences and known limits (ponytails in the code)

- **macOS Finder double-click / "Open With" on a running Lucidra** sends an Apple "open documents"
  event to the running app instead of launching a second process; winit (under iced 0.14) does
  not hand that event over, so those opens are ignored until it does. The CLI and `open -n` go
  through the socket. Upgrade: handle `application:openURLs:` once winit exposes it (or through a
  small `objc2` delegate hook).
- **Wayland** may refuse to raise the window (focus-stealing prevention without an activation
  token); the window then only asks for attention. Upgrade: forward `XDG_ACTIVATION_TOKEN`.
- **Windows** reads the pipe blocking (no overlapped IO): a same-user process that connects and
  never writes holds one of 8 sender threads (the listener never waits on it) until it exits.
- A Unix socket path over ~100 bytes (a very long home) turns single instance off for that user.
- Folders after the first file of a multi-selection are left (the command line's existing rule).
- ~~A second launch that times out after the running one did receive its paths opens them
  twice.~~ Fixed (2026-12-12): the running one opens the paths only on the sender's commit byte.

## Future: option C — "Open in new window"

Many windows of one process (iced's multi-window `daemon`), each with its own route, sharing the
one library, player and settings: an explicit "Open in new window" in menus and a `--new-window`
flag that is forwarded like any other launch. The single-instance channel stays as it is; the
message gains a "new window" flag (a new magic, `LUCIDRA2`).
