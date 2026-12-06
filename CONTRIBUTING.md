# Contributing to Lucidra

Thanks for your interest. Lucidra is in its **design phase**: the best contributions right now
are feedback on the [design review](https://github.com/AmerAlreyahi/lucidra/issues/32), bug
reports against the spikes, and testing on real hardware.

## Ground rules

- Be kind. The [Code of Conduct](CODE_OF_CONDUCT.md) applies everywhere.
- Lucidra is **local-first**: no telemetry, no analytics, no network call the user did not
  trigger or explicitly enable. PRs that add one will not be merged.
- User media is sacred: never modify or delete it without an explicit user action; deletions go
  to the trash; originals are never overwritten.
- Big changes start as an issue (or an ADR in `docs/decisions/`) before code.

## Developer setup

1. Install Rust stable (the version is pinned by `rust-toolchain.toml`; `rustup` picks it up).
2. Linux: install the windowing headers listed in the [README](README.md#building-from-source),
   plus `libmpv-dev` once the player lands.
3. `cargo build` from the repo root.

## The quality gate

Every PR must pass, on Windows, Linux and macOS CI:

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

### Golden UI snapshots

UI is verified with golden PNGs rendered offscreen by the design kit. After an intended UI
change:

```bash
LUCIDRA_UPDATE_GOLDEN=1 cargo test -p lucidra-kit --features testing
```

Look at every changed PNG, and put before/after images in the PR description.

## Pull requests

- One topic per PR; keep it small.
- [Conventional commit](https://www.conventionalcommits.org/) messages: `feat(viewer): …`,
  `fix(player): …`, `docs: …`, `chore: …`.
- **New dependencies** need a one-line justification in the PR: purpose, size impact, licence.
  Only GPL-3.0-compatible licences. Prefer `default-features = false`.
- **Performance-sensitive changes** include measured numbers (see [docs/perf.md](docs/perf.md)).
- UI changes: both themes (Daylight, Sapphire), both directions (LTR, RTL), keyboard accessible,
  strings in English and Arabic.
- Crate boundaries are enforced by a test (`crates/lucidra-app/tests/dependency_direction.rs`);
  see [docs/architecture.md](docs/architecture.md).

## Licensing of contributions

Lucidra is GPL-3.0-or-later. By submitting a contribution you agree that it is licensed under
GPL-3.0-or-later. Files ported from OpenCircle keep their MIT notice.

## For AI coding agents

Read [AGENTS.md](AGENTS.md) — it is binding for agents working on this repo.
