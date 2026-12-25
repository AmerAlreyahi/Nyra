# Spec SF: where it comes from

Once a server is connected, a page shows its photos, films or songs among the ones of this computer. The filter says
from where: everywhere, this computer, or one server. Design: `design/canvas/source-filter` (boards 1 to 3), approved
by the owner 2026-12-25. Code: `crates/lucidra-app/src/origin.rs`, `view/origin.rs`; `Catalog::both`.

- **AC-SF-1** Timeline, Videos, Favorites and Music have the button "Everywhere ▾" in their filter row while a server
  of that kind is connected and shown. Without one there is no button, and the page is as it was.
- **AC-SF-2** Its list has Everywhere, This PC and each server, with how many items each has and how the server is.
  A file that is on this computer and on the server counts, and shows, under both.
- **AC-SF-3** A pick filters at once, with the page's other chips. The button is then filled, says the pick, and has a
  ✕ that goes back to everywhere. Timeline, Videos and Favorites share one pick; Music has its own.
- **AC-SF-4** It is not saved: Nyra opens on everywhere. When its server is disconnected or hidden the pick is
  everywhere again.
- **AC-SF-5** A pick that leaves the page empty says so, with "Show everything".
- **AC-SF-6** 100,000 items are filtered in 16 ms or less.

Differences from the drawing: the picked row has its check in the icon's place, as in every menu of Nyra.
Out of scope: the Folders, People, Categories and search pages.
