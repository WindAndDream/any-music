---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# Fix content-area flash when collapsing the desktop sidebar

[中文](../../../../../zh-cn/变更/验收/2026/12/侧栏收起内容闪烁修复.md)

Eliminate the intermittent content-area flash when transitioning the desktop sidebar from expanded to collapsed in Favorites and synchronously across all other Classic sections (Listen Later, Playlists, Downloads, Playback History, Discover, Tags, Plugins).

## Implemented changes

- **Avoid dynamic scroll-root layer toggling (`MusicAppShell.vue`, `packages/theme-default/src/styles/index.scss`)**: removed temporary `will-change: transform` from `.music-app-shell--sidebar-transition.music-app-shell--sidebar-collapsed > .music-app-shell__content` because the content surface moves via parent `grid-template-columns` rather than its own `transform`, eliminating compositor layer promotion/demotion flashes on collapse across every Classic section; also extended subtle expand surface coverage to Downloads (`.download-collection__surface`).
- **Pre-render pending virtual scroll-anchor window & sync scrollOffset before paint (`use-virtual-scroll-context.ts`, `use-virtual-scroll-anchor.ts`, `use-measured-virtual-grid.ts`, `VirtualTrackCardGrid.vue`)**: added `syncScrollOffset()` to `useVirtualScrollContext`, exposed `pendingScrollOffset` from `useVirtualScrollAnchor` so virtual grids keep anchored cards mounted across column-count changes, recognized browser `scrollTop` clamping during extent shrinks instead of treating clamping as a user scroll, and synchronized `metrics.scrollOffset` before paint so virtualized views (Favorites, Listen Later, Playlists, Downloads, Playback History, Discover) never paint a blank frame while waiting for an async DOM `scroll` event.
- **Keep virtual natural height measurements untransformed during sidebar FLIP (`use-sidebar-grid-motion.ts`)**: targeted `.virtual-grid-cell__flip` (falling back to the cell on non-virtual grids) while keeping `data-am-grid-moving` on the outer cell so sidebar scaling cannot contaminate `getBoundingClientRect()` height reads.

## Verification status

- [x] Automated checks (`pnpm --filter @any-music/ui test`, `pnpm --filter @any-music/theme-default test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`) passed.
- [ ] Live Tauri desktop and installed Userscript visual inspection on expanded -> collapsed transitions (scrolled and top-of-list, column-crossing and same-column widths) across Favorites, Listen Later, Playlists, Downloads, Playback History, Discover, Tags, and Plugins — open pending explicit live runtime check.

Next: run live visual verification in Tauri desktop and installed Userscript when requested.
