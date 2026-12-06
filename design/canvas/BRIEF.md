# Brief: Lucidra app screens as Design canvas artboards

Goal: the owner wants to SEE THE REAL APP, clearly: every main screen of Lucidra inside the real app shell,
high fidelity, realistic content. Not component sheets.

## Files
- Write each screen as ONE self-contained file `<Name>.dc.html` in
  `/tmp/claude-0/s/671748564517/scratchpad/canvas/project/` (flat, no subfolders). Do NOT publish anything
  and do NOT edit canvas.json — the lead publishes. Do not edit other workers' files.
- REFERENCE (copy its structure exactly): `LibraryTimeline.dc.html` in that folder. Every app-window screen is a
  1440×900 window with: the same 48 px title bar, the same 246 px floating nav card (copy the nav markup and
  change only which item is active and the counts if needed), and a floating content card on the
  Sapphire pane. Copy the `<helmet>` block verbatim (fonts + photo placeholder classes `.ph.sunset/.mount/
  .city/.dunes/.beach/.port/.forest/.abstract`) — use those classes for every photo/video/album-art surface.
  Viewer and Player screens are full-window media (no nav card): the 48 px title bar sits over the media
  in a dark glass band or hides, and chrome floats on the media.
- Format rules (break any and it silently fails): keep `<script src="./support.js"></script>` exactly;
  everything inside `<x-dc>…</x-dc>`; close every element, quote every attribute; inline `style="…"` for
  all styling (helmet only for the copied basics); the final
  `<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":1440,"height":900}}'>` block with
  `class Component extends DCLogic { renderVals() { return {}; } }` (change $preview if the frame size differs);
  no `{{expressions}}` needed — write all copy as literal markup; no `<iframe>`, no scripts building UI,
  no network except the Google Fonts link already in the helmet; no emoji — glyphs may be simple Unicode
  symbols (▶ ❚❚ ⏮ ⏭ ♥ ★ ⌕ ✕ ‹ › ⋯) or small inline stroke `<svg aria-hidden="true">`; real `<button>`,
  `<a href="#">`, `<input>`+`<label>`; `aria-label` on icon-only buttons. Keep each file ≲ 16 KB.
  `<title>` = the screen name. Root element fixed at the frame size.

## Design language (exact tokens — Sapphire theme, accent "Iris")
pane/sidebar #091224 · window body (content card) #0c172e · floating card/widget #101f3d · raised control
#1c3664 (hover #23427a) · recessed track #071021 · rim 1px rgba(155,205,255,0.17) · divider
rgba(155,205,255,0.085) · hover rgba(155,205,255,0.065) · text #f0f7ff · text_sub #879ab8 (or
rgba(198,222,255,0.66)) · nav idle text #c6deff · accent #b197ff · accent_soft rgba(177,151,255,0.18) · text on
accent fill #020617 · success #34d399 · danger #fb7185 · warn #f59e0b · glass over media rgba(8,12,24,0.72) ·
video stage #000 · viewer stage #08101f.
Radii: floating card 18, window 16, tiles 8, controls 8–10, pills 999. Gutter 12. Icon buttons 34, main
media button 44, toolbar pill height 36, menus 244 wide with 34 px rows, slide-over panel 380 wide.
NO drawn shadows anywhere (no box-shadow; elevation = fills + 1 px rims). Inter for Latin, Noto Sans Arabic
for Arabic. Calm, uncluttered, content first: media fills the window, chrome floats. Realistic, specific
content (real-looking file names like IMG_2041.HEIC, camera Pixel 8 Pro, Amman/Wadi Rum/Aqaba places,
real song/album names you invent plausibly, durations, sizes). No lorem ipsum. Text contrast ≥4.5:1.

## Product facts to reflect (from PLAN.md §5, §7)
Search query language with tokens (`is:ultrawide tag:wallpaper -is:dupe`, `type:video duration:>10m`),
filter chips = tokens, smart albums = saved queries; timeline rail; justified grid; info panel (EXIF,
histogram, location, tags, albums); compare view (2-up synced zoom); player: scrubber with chapter ticks,
A-B loop, hover thumbnail preview, subtitle/audio menus, speed, PiP mini player, resume prompt; audio
now-playing with queue; duplicates review with "space you will free" and auto-pick best; wallpaper manager
with per-monitor rules and aspect matching (ultrawide monitor gets ultrawide images); storage insights;
trash (30-day); settings pages; first-run onboarding (add folders, theme, language EN/العربية);
sources (Immich, Navidrome/OpenSubsonic, Jellyfin; off by default, network notice). Privacy: no account,
no telemetry.

## When done
Report the list of files you wrote with their frame size (w×h) and a one-line description each.
Do not verify by rendering; just write carefully and re-read each file once for unclosed tags.
