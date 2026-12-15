---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# Smooth bidirectional sidebar content motion and container-query optimization

[中文](../../../../../zh-cn/变更/验收/2026/12/侧栏展开内容过渡优化.md)

Restore smooth desktop content and card transitions when expanding the sidebar (collapsed -> expanded), while keeping collapse, rapid reversals, and high frame rates without per-frame content reflows or container-query thrashing.

## Implemented changes

- **Zero-settle-reflow desktop shell transition (`MusicAppShell.vue`, `packages/theme-default/src/styles/index.scss`)**: removed the 2-frame `isPreparingSidebarExpansion` stall; during expansion, `.music-app-shell__content` keeps the collapsed-rail outer width anchored to the far edge with rail-side padding equal to the rail delta (moved into `.classic-catalog__view` for Discover, with subtle surface background extended behind the rail across collections, downloads, and Discover) so the inner content-box lays out once at the final expanded width immediately while animating cards remain unclipped across the rail strip and settle requires zero reflow or end-frame snap; collapse retains the rail-anchored slide without dynamically toggling `will-change: transform` on the scrolling content container, and desktop sidebar uses `contain: layout style paint`.
- **Unified bidirectional GPU FLIP card motion (`use-sidebar-grid-motion.ts`, `VirtualTrackCardGrid.vue`, `use-virtual-scroll-anchor.ts`)**: captures live visible on-screen bounds before the single width change on both expand and collapse (including column-count changes and mid-flight reversals) and animates visible cards smoothly into their final positions and sizes with GPU-composited `translate` + `scale` (`transform-origin: 0 0`); virtual grids target `.virtual-grid-cell__flip` so natural measurements stay untransformed, pre-render the pending scroll-anchor window and synchronize `scrollOffset` before paint (including browser-clamped shrink recovery), and wait one `nextTick` while suspending duplicate `useVirtualGridMoveTransition`. Connected across `VirtualTrackCardGrid`, `TrackCardGrid`, `CollectionGrid`, and `ClassicPlugins`.
- **Card container-query deduplication and CSS containment**: disabled redundant nested `am-track-card` inline-size containers inside virtual cells (`QueueTrackRow`, `DownloadTrackRow`, `ClassicHistoryContent`) and added safe `contain: layout style` boundaries on `MinimalTrackCard`, `CoverPlaylistCard`, and `.classic-plugin-card` (plus `contain: layout style paint` on `.am-minimal-track__cover`).

## Verification status

- [x] Automated checks (`pnpm --filter @any-music/ui test`, `pnpm --filter @any-music/theme-default test`, `pnpm --filter @any-music/card-styles test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`) passed.
- [ ] Live Tauri desktop and installed Userscript visual/frame-time inspection (Discover, Listen Later, Favorites, Playlists, Downloads, History, Plugins; left/right rail, same-column and column-crossing widths, rapid reversals, reduced motion) — open pending explicit live runtime check.

Next: run live visual and frame-time verification in Tauri desktop and installed Userscript when requested.
