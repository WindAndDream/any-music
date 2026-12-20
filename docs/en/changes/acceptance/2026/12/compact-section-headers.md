---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# Compact Classic section headers and move count badges to top bar

[中文](../../../../../zh-cn/变更/验收/2026/12/紧凑板块顶栏与计数迁移.md)

Remove the duplicated in-content intro/heading blocks (section titles, description text, and their reserved spacing) across all Classic sections, and unify each section's primary-tinted count/summary badge on the right side of the top bar (immediately left of the platform picker in Discover).

## Implemented changes

- **Unified top-bar right-side badges (`ClassicRoot.vue`, `ProductTopBar.vue`, `TagManagementPage.vue`, `DownloadSummary.vue`, `PluginSummary.vue`, `_foundation.scss`)**: enabled the top-bar `#source` badge across desktop and mobile for all eight Classic sections (`catalog`, `queue`, `favorites`, `playlists`, `tags`, `downloads`, `history`, `plugins`); placed Discover's music-list count badge immediately left of `MusicSourcePickerButton`, aligned desktop `DownloadSummary` and `PluginSummary` dimensions with `.product-top-bar__queue-count`, and updated `ProductTopBar` to use a content-sized `minmax(0, auto)` source track while bounding `.product-top-bar__source-context` at `240px` (`180px` at `<= 960px`).
- **Removed in-content section headers/intros and aligned spacing (`CatalogDrawerListHeader.vue`, `CatalogDrawerList.vue`, `ClassicCollectionSurface.vue`, `ClassicCollectionContent.vue`, `ClassicPlaylistOverview.vue`, `ClassicHistoryContent.vue`, `TagManagementOverview.vue`, `ClassicPlugins.vue`, `DownloadCollectionContent.vue`, `ClassicDownloads.vue`, `_collection-chrome.scss`, `_catalog.scss`)**: removed `.catalog-drawers__intro` (keeping mobile `.catalog-drawers__session`), removed `ClassicCollectionSurface`'s header/intro and `DownloadCollectionHeading.vue`, and unified top surface padding (`var(--am-space-2)`) with `toolbar-divider` (`--am-collection-toolbar-inset-start: var(--am-space-2)`) so every section shares consistent resting and sticky spacing.

## Verification status

- [x] Automated repository checks (`pnpm test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`, `pnpm check:privacy`).
- [ ] Live Tauri desktop and installed Userscript visual inspection across all eight sections (desktop wide/narrow and mobile, light/dark, empty/populated, scrolled sticky toolbar) — open pending explicit live runtime check.

Next: run live visual verification in Tauri desktop and installed Userscript when requested.
