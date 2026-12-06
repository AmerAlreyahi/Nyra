# Changelog

All notable changes to Lucidra are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/) (pre-1.0: `0.N.0-alpha` per phase).

## [Unreleased]

### Added
- Workspace skeleton (9 crates), CI gate on Windows, Ubuntu and macOS, crate dependency-direction test.
- Master plan, agent rules, ADR 0001 (iced 0.14 + wgpu, CPU-drawn golden snapshots).
- Roadmap: milestones v0.0 → v1.0, issues and epics.
- Design system port from OpenCircle (in progress).
- Design spec, component specs and flows (in progress).
- Phase 0 spikes: video (mpv in iced), image decoding, 100k-item grid (in progress).
- App shell: the library window with sidebar A (grouped, collapsible to an icon rail), a top bar
  (back, forward, search field), placeholder pages, back/forward navigation, keyboard shortcuts
  (Ctrl+B, Ctrl+,, Ctrl+K, ?, Alt+arrows, Esc) and a shortcut sheet; Settings as a centred
  dialog with a working Appearance page (mode + colour theme per mode, English / Arabic with
  live right-to-left, reduce motion, density stored); settings, window and sidebar state
  remembered in `settings.toml`; `lucidra --version`.
- Kit: Lucidra's Iris accent in Daylight and Sapphire; the `sidebar` component.
