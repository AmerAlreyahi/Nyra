# Contributing to Nyra

Thanks for your interest. Nyra 0.1.0 is out: the best contributions right now are bug reports
from real use, testing on real hardware, and translations
([docs/translations](translations/README.md)).

## Ground rules

- Be kind. The [Code of Conduct](CODE_OF_CONDUCT.md) applies everywhere.
- Nyra is **local-first**: no telemetry, no analytics, no network call the user did not
  trigger or explicitly enable. PRs that add one will not be merged.
- User media is sacred: never modify or delete it without an explicit user action; deletions go
  to the trash. The one edit that writes to an original is Rotate: the user presses it, no
  quality is lost, and the new file is checked before it takes the old one's place.
- Big changes start as an issue (or an ADR in `docs/decisions/`) before code.

## Developer setup

1. Install Rust stable (the version is pinned by `rust-toolchain.toml`; `rustup` picks it up).
2. Linux: install the windowing headers listed in the [README](../README.md#building-from-source),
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
- **Performance-sensitive changes** include measured numbers (see [docs/perf.md](perf.md)).
- UI changes: both themes (Daylight, Sapphire), both directions (LTR, RTL), keyboard accessible,
  strings in English and Arabic.
- Crate boundaries are enforced by a test (`crates/lucidra-app/tests/dependency_direction.rs`);
  see [docs/architecture.md](architecture.md).

## Licensing of contributions

Nyra is GPL-3.0-or-later. By submitting a contribution you agree that it is licensed under
GPL-3.0-or-later. Files ported from OpenCircle keep their MIT notice.
