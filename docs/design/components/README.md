# Lucidra components (PLAN §5.2)

These are new components, built on the ported kit (`crates/lucidra-kit`). Tokens, keys (§10.3),
RTL rules (§6), focus (§8) and media-surface rules (§9) are defined once in
[`../README.md`](../README.md). Each spec here refers to them and does not repeat them.

| Component | Purpose | Kit primitives | Used on screens | Review PR |
|---|---|---|---|---|
| [floating_toolbar](floating_toolbar.md) | Auto-hiding controls card over media | `floating_card`, `surface::Tray`/`segment`, `icon_button`, `tooltip`, NEW `fade` | Viewer, Player, Compare | 1 |
| [scrubber](scrubber.md) | Video seek bar: hover preview, chapters, A-B, buffered | `slider` (look only), `progress`, `surface::hint`, `chip` | Player, Mini player | 1 |
| [media_grid](media_grid.md) | Virtualised justified/square grid, sections, multi-select | `focus::Stop`, `scroll`, `chip`, `thumb` (ring precedent) | Library, Albums, Search, Trash, Duplicates | 2 |
| [timeline_rail](timeline_rail.md) | Scrubbable year/month scrollbar | `surface::hint`, `scroll` | Timeline | 2 |
| [filter_bar](filter_bar.md) | Search field + chips + query autocomplete | `field::input`, `chip`, `dropdown`/`search_card`, `keycap` | Library title bar | 2 |
| [info_panel](info_panel.md) | Slide-over metadata panel | `slide_over`, `edge_slide`, `section`, `setting_row`, `chip`, `divider` | Viewer, Player, Library | 1 |
| [mini_player](mini_player.md) | PiP window for video, compact audio player | `floating_card`, `icon_button`, `motion::DOCK`, scrubber (thin) | Mini player window | 1 |
| [now_playing](now_playing.md) | Audio view: art, queue, progress | `floating_card`, `side_panel` rows, scrubber, `icon_button` | Player (audio) | 1 |
| [compare_view](compare_view.md) | 2 or 4 images, synced zoom/pan | Viewer stage ×N, `floating_toolbar`, `segmented` | Viewer, Duplicates | 1 (Viewer) / 2 (Duplicates) |
| [context_menu](context-menu.md) | The one right-click menu, every place (kit style E floating menu drawn as Liquid Glass) | `option_list::floating_menu`, `floating_item`, `floating_separator`, `place`, NEW `glass::panel` | Everywhere ([flow 7](../flows/context-menus.md)) | context menus |
| [empty_state](empty_state.md) | Actionable empty and zero-result states | `button` (CTA), `icon`, `text` roles | All library views, Search, Trash, Sources | 2 |

Every spec has the same sections: purpose, anatomy, kit primitives, sizes and tokens, states,
keyboard, RTL, motion, accessibility, open questions.
