# Manual test results — Windows 11, owner's PC (2026-12-12, local lead)

Machine: Windows 11 Pro, NVIDIA GeForce RTX 3090 (driver 32.0.16.2147), one 1920 × 1080 monitor
(a USB monitor driver is installed but no second screen was attached). Build: CI run 48981370111
(commit `e3b142e`), installed per user with `Lucidra-Setup-x64.exe /VERYSILENT` (owner OK), run
with a separate test profile (`LUCIDRA_DATA_DIR` / `LUCIDRA_CACHE_DIR` under
`%USERPROFILE%\lucidra-test\ui`). Test media: `scripts/fixtures.sh --quick` into
`%USERPROFILE%\lucidra-test\media`, plus `images\a,b.png`. Driven through screen control.

| Test | Result | Notes |
|---|---|---|
| Cold start / idle RAM per graphics API | ❌ over budget | numbers in `docs/perf.md` ("First real-hardware numbers", "One graphics API on Windows"); DX12 now the default (owner) |
| Idle CPU, nothing open / photo open / Viewer chrome hidden | ✅ 0 % | 20 s and 15 s samples |
| Single instance: second launch with a photo | ✅ | 220 ms to exit, one process, the photo shows in the running window |
| Single instance: second launch with a film while the Viewer is open | ✅ | 160 ms; the running window switches to the Player and plays |
| Single instance: kill (Task Manager-style force) then start | ✅ | starts normally, window up |
| `a,b.png` from the command line | ✅ | opens in the Viewer, "1 / 23" for its folder |
| `a,b.png` › right-click › Open with… | ✅ same as Windows | Lucidra calls `ShellExecuteW("open")`; on this PC Windows itself shows the "How do you want to open" chooser for every `.png` (also from PowerShell `Start-Process`, comma or not): a machine setting, not Lucidra |
| Glass menu over a photo (Viewer) | ✅ | frosted, the photo's colours through it, no hitch when it opens |
| Viewer chrome fade out after 2 s still, back on mouse move | ✅ | |
| Player glass controls card over a film | ✅ | |
| First-run window, empty Timeline | ❌ layout | at the default first-run size the found-folders checklist is cut off at the bottom and "Add these folders" is not visible (short window); maximised it is fine. Goes to the non-wide/short layouts work |
| Glass menus over the library grid, Settings › Reduce transparency / motion, floating player | not run | the test profile's library could not be filled: the folder picker is a system dialog the screen-control tool may not type into; next time point the test profile at the media folder another way (e.g. a `--add-root` dev flag or the owner adds it once) |
| Two monitors / Interface size | not run | needs a second screen attached |
