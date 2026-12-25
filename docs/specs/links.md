# Spec LK: links you opened

A YouTube video, a radio or a live stream is a link, not a file of the library. The Videos page keeps the ones the user
opened at its top. Design: `design/canvas/source-filter` ("YouTube and streams"), approved by the owner 2026-12-25.
Code: `lucidra-core` `settings_links.rs`, `crates/lucidra-app/src/app/opened.rs`, `view/opened.rs`.

- **AC-LK-1** A link that plays is the first of "Links you opened": its name, where it is from, the day, how long it is
  or "Live". Each once, the newest first, 24 at most besides the kept ones.
- **AC-LK-2** A press plays it. "Open a link…" stands beside the title. More than fit in a row: "Show all".
- **AC-LK-3** The heart keeps a link: it does not make room for newer ones.
- **AC-LK-4** The list is in Nyra's settings file on this computer and goes nowhere. An address with a name and a
  password in it is never written down. Settings › Player › Remember the links you open turns it off, which clears it.
- **AC-LK-5** A right-click has Play, the heart, Remove from this list, Clear the list.
- **AC-LK-6** Its picture is one of what plays, taken after five seconds. Nothing is asked of the internet for it. A
  radio, or a link left before that, has a glyph.
- **AC-LK-7** The links scroll with the page. While the page is filtered to this computer or a server they are not there.
  With no video in the library the page shows the links alone.
