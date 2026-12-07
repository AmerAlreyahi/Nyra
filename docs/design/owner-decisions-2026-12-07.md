# Owner decisions, 2026-12-07 (look and feel, menus)

Answers to the polish proposal (`docs/design/research/2026-12-07-why-ms-photos-looks-better.md`)
and the context-menu design (`docs/design/flows/context-menus.md`).

| Topic | Decision |
|---|---|
| "Blur" | The owner means **Liquid Glass** (ADR 0008), not an OS window backdrop. No Mica/Acrylic for now. |
| Iris accent | **Dropped.** Sapphire and Daylight go back to OpenCircle's own accents (`#38bdf8`, `#2563eb`). |
| Spacing | **More gap** between the search bar and the two main cards; **more inner padding** in cards so text is cut (ellipsis/fade) before it reaches a card's edge. Page title: the proposed 28. |
| Sidebar width | **Keep** as is. |
| Group headings | **Keep UPPERCASE.** |
| Menu rows for features not built yet | **Hidden**, not dimmed. |
| Open with… | **One row** that opens the file in the OS default app (no app list yet). |
| Glass in light vs dark themes | Initially by theme: **light themes → light glass, dark themes → dark glass.** Owner may revisit. |
| Motion | **Approved:** retune the kit to `docs/design/motion.md` (soft, short, no bounce). |
| Glass outside media (snapshot) | Explained to the owner; **waiting** for the answer. |
| Tooltips | None on universally familiar controls (design spec §1.4). |
| Viewer info panel | **Docked mode removed**; floating only. |
