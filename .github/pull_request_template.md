## What and why

<!-- One topic per PR. Link the issue: Closes #N -->

## Checklist

- [ ] Gate passes locally: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- [ ] No new network call, telemetry or data leaving the machine (or: it is behind a Settings switch, off by default)
- [ ] New dependencies justified below (purpose, size impact, licence — GPL-compatible)
- [ ] UI changes: golden snapshots updated; before/after images below; both themes, LTR + RTL, keyboard
- [ ] Strings in English and Arabic
- [ ] Perf-sensitive: measured numbers below
- [ ] Docs / ADR updated if behaviour or architecture changed

## New dependencies

<!-- crate — purpose — size impact — licence -->

## Screenshots / numbers

## Manual test (if it needs a real machine)
