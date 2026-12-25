---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# Sidebar toggle content transitions and overflow

[中文](../../../../../zh-cn/变更/验收/2026/12/侧栏内容过渡与布局优化.md)

Ensure desktop sidebar expand/collapse in both windowed and fullscreen layouts smoothly transitions the gray content surface, empty states, toolbar buttons, tag tiles, detail handles, and notices with GPU-composited motion, while eliminating window-mode vertical jumps in Discover and transient horizontal scrollbars in Plugin Center and other sections.

## Implemented changes

- **Viewport-stable page padding (`_catalog.scss`, `_library.scss`, `_foundation.scss`, `ClassicDownloads.vue`)**: anchored `--am-catalog-page-padding`, `--am-queue-padding`, and `.product-view` padding to `clamp(var(--am-space-4), 2.2vw, var(--am-space-7))` instead of `2.2cqi` (`am-content`), eliminating the ~4px window-mode vertical upward jump in Discover on expand and the far-edge/button snap across all sections.
- **Refined gray surface and toolbar transitions (`packages/theme-default/src/styles/index.scss`)**: widened the collapse page-gutter mask (`::after`) to `calc(var(--am-catalog-page-padding) + var(--am-shell-rail-delta) + 4px)` so main-thread/compositor phase offset cannot expose a gray seam beside the retracting rail, and matched the 2px overlap on expand toolbar/header `::before` strips to prevent fractional-DPI seams.
- **GPU-composited empty-state motion (`MusicAppShell.vue`, `use-sidebar-surface-motion.ts`, `MusicListEmptyState.vue`)**: published side-agnostic `--am-shell-center-from` and `--am-shell-center-play` tokens; added `useSidebarSurfaceMotion` to animate `MusicListEmptyState`'s dashed panel frame (`translate` + `scale`) and centered prompt copy (pure `translate` without text distortion) inside `.music-app-shell__content`, supporting left/right rails, mid-flight reversals, and reduced motion.
- **Remaining content module transitions (`TagManagementResults.vue`, `_tags.scss`, `packages/theme-default/src/styles/index.scss`)**: connected `useSidebarGridMotion` (`hasKeyedColumnMotion: true`) and `contain: layout style` to `.tag-management__tag-list`; targeted `.playlist-overview__actions > button` cleanly without moving its divider bar; animated `.catalog-page__collapse-handle` and `.list__message` with `--am-shell-center-play` (`translate` so existing `translateX(-50%)` composes); animated plugin/tag/playlist/catalog notice and criteria bars.
- **Horizontal scrollbar prevention (`MusicAppShell.vue`, `_plugins.scss`, `DownloadCollectionContent.vue`, `CatalogDrawerListHeader.vue`)**: switched `.music-app-shell__content` to `overflow: hidden auto` and sized start-aligned filter strips (`.classic-plugins__filters`, `.download-collection__tabs`, `.catalog-drawers__states`) with `justify-self: start; max-inline-size: 100%` so translating toolbars and FLIP cards never trigger a bottom horizontal scrollbar.

## Verification status

- [x] Automated root gates (`pnpm privacy:setup`, `pnpm check:privacy`, `pnpm check:privacy:history`, `pnpm test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`) passed.
- [ ] Live Tauri desktop (windowed 1280x850 and fullscreen) and installed Userscript visual/frame-time inspection across all sections (Discover lists & tracks, Listen Later, Favorites, Playlists overview & detail, History, Downloads, Tags, Plugins; empty & populated states, left/right rail, rapid reversals, light/dark themes, reduced motion) — open pending explicit live runtime check.

Next: run live visual and frame-time verification in Tauri desktop and installed Userscript when requested.
