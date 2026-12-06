# Repository settings (apply by hand)

The cloud agent's GitHub access cannot change repository settings, so these are applied by the
owner. Two ways: the web UI, or the `gh` commands below run on your own machine.

## Values

| Setting | Value |
|---|---|
| Description | Native, GPU-accelerated media player and local media library for photos, video and audio. Rust + iced + mpv. Local-first, no telemetry. |
| Website | _(empty until there is a site)_ |
| Topics | rust, iced, mpv, media-player, image-viewer, video-player, music-player, photo-library, media-library, wgpu, local-first, privacy, linux, windows, rtl, gpl3 |
| Features | Issues on; Discussions on; Wiki off (docs live in `docs/`); Projects on |
| Pull requests | Squash and rebase merging on; merge commits off; auto-merge on; delete head branches automatically |
| Security | Private vulnerability reporting on; Dependabot alerts on; Dependabot security updates on |
| Branch protection (`main`) | Require a PR; require status checks `gate (ubuntu-latest)`, `gate (ubuntu-22.04)`, `gate (windows-latest)`, `gate (macos-latest)`; no force pushes; no deletion |
| Social preview | Upload the chosen logo once picked (design review) — Settings → General → Social preview |

## Web UI

- **About** (gear icon on the repo home page): description, topics.
- **Settings → General**: Features (wiki off, discussions on); Pull Requests section.
- **Settings → Code security**: private vulnerability reporting, Dependabot alerts and security updates.
- **Settings → Rules → Rulesets → New branch ruleset** for `main` with the rules above.

## Or with `gh` on your machine

```bash
gh repo edit AmerAlreyahi/lucidra --description "Native, GPU-accelerated media player and local media library for photos, video and audio. Rust + iced + mpv. Local-first, no telemetry." --enable-wiki=false --enable-discussions --delete-branch-on-merge --enable-squash-merge --enable-merge-commit=false --enable-rebase-merge --enable-auto-merge --add-topic rust,iced,mpv,media-player,image-viewer,video-player,music-player,photo-library,media-library,wgpu,local-first,privacy,linux,windows,rtl,gpl3
```

```bash
gh api -X PUT repos/AmerAlreyahi/lucidra/private-vulnerability-reporting && gh api -X PUT repos/AmerAlreyahi/lucidra/vulnerability-alerts && gh api -X PUT repos/AmerAlreyahi/lucidra/automated-security-fixes
```

Set the branch protection after the design PR merges (so the required check names exist on `main`).
