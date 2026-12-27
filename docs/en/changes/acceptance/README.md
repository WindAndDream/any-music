---
documentType: documentation-index
runtimeScope: repository
---

# Change acceptance

[中文](../../../zh-cn/变更/验收/文档索引.md)

Check the applicable real-world scenarios for each implemented scope. Store acceptance records under `YYYY/MM/` by month (latest recorded evidence/activity month for `awaiting-acceptance`, or acceptance month for `passed`), keeping only this index at the directory root. Each page records its own evidence, open cases and next action. Use [temporary acceptance](../temporary-acceptance/README.md) only after the user's explicit approval of an incomplete scope.

## Awaiting acceptance

| Scope                                                                                      | Next check                                                                            |
| ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| [Auto-dismiss backend sync error top toast](2026/12/sync-error-toast-auto-dismiss.md)      | Live Web, Userscript, or Tauri check of sync-error toast auto-dismiss and hover pause |
| [Dynamic port fallback for unified Rust backend](2026/12/backend-dynamic-port-fallback.md) | Live port-occupied check for `am-web-service --local`, Web, Tauri, and Tampermonkey   |
| [Fix Web Bilibili search](2026/12/fix-web-bilibili-search.md)                              | Live Web Discover search check for Bilibili and NetEase against `am-web-service`      |
| [Unified Rust backend](2026/12/unified-rust-backend.md)                                    | Live Web, Tampermonkey, and Tauri desktop verification against local/HTTPS backend    |
| [Release 0.3.2](2026/12/release-0-3-2.md)                                                  | Candidate build matrix and maintainer and tester acceptance                           |
| [Release 0.3.1](2026/12/release-0-3-1.md)                                                  | Candidate build matrix and maintainer and tester acceptance                           |
| [Release 0.3.0](2026/12/release-0-3-0.md)                                                  | Candidate build matrix and maintainer and tester acceptance                           |
| [Userscript themes](2026/11/theme-userscript.md)                                           | Current installed production bundle and physical input                                |
| [Windows themes](2026/11/theme-windows.md)                                                 | Physical input and real system dialogs                                                |
| [Android themes](2026/10/theme-android.md)                                                 | Broader devices, configurations and longer sessions                                   |
| [Library virtual lists](2026/11/virtual-library-lists.md)                                  | Individual consumer check before staging or production activation                     |
| [Catalog virtual lists](2026/11/virtual-catalog-lists.md)                                  | Real paging, input and Windows host/child handoff                                     |
| [Desktop plugins](2026/12/desktop-plugin-delivery.md)                                      | Interactive native rollback/file dialogs and actual OS installer registration         |
| [Desktop source authentication](2026/11/desktop-source-gateways.md)                        | Live declarative gateway and account-bound pagination                                 |
| [Android release](2026/10/android-release.md)                                              | Signed-release transport, physical minimum-device and channel checks                  |
| [Android audio and playback](2026/10/android-audio.md)                                     | Ducking, calls, physical routes and broader devices                                   |
| [Sidebar expand content motion](2026/12/sidebar-expand-content-motion.md)                  | Live Tauri/Userscript expand/collapse/reversal smoothness and frame times             |
| [Sidebar collapse content flash](2026/12/sidebar-collapse-content-flash.md)                | Live Tauri/Userscript collapse stability across scrolled and top-of-list sections     |
| [Sidebar content surface transitions](2026/12/sidebar-surface-transition.md)               | Live Tauri/Userscript left/right rail gray surface and toolbar edge smoothness        |
| [Sidebar toggle content transitions](2026/12/sidebar-content-transitions.md)               | Live windowed/fullscreen Tauri/Userscript empty-state, button, tag & overflow check   |
| [Compact section headers](2026/12/compact-section-headers.md)                              | Live Tauri/Userscript visual check of top-bar badges and section spacing              |
| [Tauri desktop playlist file picker](2026/12/tauri-playlist-file-picker.md)                | Live Tauri Windows check of Upload Cover and Import Playlist native file dialogs      |
| [Desktop settings dialog](2026/12/desktop-settings-dialog.md)                              | Live Tauri/Userscript check of PC settings fade/scale transition and mobile sheet     |

## Passed

### 2026-12

- [Web full-stack architecture](2026/12/web-fullstack-architecture.md) · Unified server-authoritative Classic workbench (`standalone` / `local-service` / `remote-service`), layered `am-web-service` with SQLite WAL and Schema v3 migrations, controlled covers, read-only source gateway, HTTPS deployment smoke check, and live browser acceptance.
- [Web service store lock timeout](2026/12/web-service-store-lock-timeout.md) · Raised `am-web-service` store mutex wait and SQLite `busy_timeout` from 250 ms to 5 s with a deterministic >250 ms write-stall contention regression test.
- [Grid and sidebar performance](2026/12/grid-performance.md) · Sparse O(K log K) row geometry, native border-box ResizeObserver direct measurement, synchronized breakpoint CSS reads and matched GM/Tauri BEFORE/AFTER remeasurement.
- [Release 0.2.0](2026/12/release-0-2-0.md) · Published `v0.2.0` release closed on user decision as superseded by `v0.2.1` installed-runtime acceptance.
- [Discover grid focus in installed Userscript](2026/12/catalog-grid-focus-userscript.md) · Bilibili results, Track Actions, focus return and Discover directory in installed Tampermonkey.
- [Song actions dialog](2026/12/song-actions-dialog.md) · Narrow Discover and Downloads summary, full-name preview, focus return and reduced-motion eye hover in Tauri and Userscript.
- [Playback failure feedback and automatic skipping](2026/12/playback-failure-feedback.md) · Top notice, persisted auto-skip switch and single-pass stop on all-failing queues in Tauri and Userscript.
- [Operator toggle in Userscript and additional collections](2026/12/operator-list-jump-follow-up.md) · Zero scroll/card jump and focus return across long collections and platform groups in Tauri and Userscript.
- [PR branch preflight](2026/12/pr-branch-preflight.md) · Topic names are checked before committing. The guide covers PR ancestry and scope.
- [Web product storage isolation](2026/12/web-product-storage-isolation.md) · Classic writes and remount, SQLite process restart and runtime storage adapter checks with synthetic data.
- [Web local ownership preflight](2026/12/web-local-ownership-preflight.md) · Synthetic Classic and SQLite checks verify current ownership and preserve source data.
- [Web local SQLite workbench](2026/12/web-local-sqlite.md) · Local Chrome creates and restores a SQLite playlist after reload and service restart.
- [Web HTTPS deployment smoke check](2026/12/web-https-smoke.md) · Release assets, private playlists and SQLite restart on a loopback HTTPS subpath.
- [Web Classic local playlist editing](2026/12/web-classic-local-playlist-editing.md) · Rename, reorder, remove and replay after reloading the local build in Chrome.
- [Rust Web playlist service](2026/12/web-host-playlists.md) · Local synthetic bearer checks, private playlists and SQLite restart.
- [First Web workbench flow](2026/12/web-first-workbench-flow.md) · Chrome audio signal, playlist save and replay after a full reload.
- [Plugin package dependency audit](2026/12/plugin-package-audit.md) · Patched Dalek dependency, strict signature tests and root Rust audit.

### 2026-11

- [Release 0.2.1](2026/11/release-0-2-1.md) · Candidate, Windows hotfix acceptance, publication and back-merge.
- [Android release compilation](2026/11/android-release-compilation.md) · Required native CI and both Android ABIs package successfully.
- [Windows Discover grid focus](2026/11/catalog-grid-focus.md) · Bilibili results, Track Actions and return to Discover.
- [Windows Listen Later operator toggle](2026/11/operator-list-jump.md) · Scroll position stays stable in development and production builds.
- [Studio interface retirement](2026/11/retire-studio-ui.md) · Removal and stored preference fallback.
- [Discover favorite button](2026/11/catalog-favorite-label.md) · Short label and batch action.
- [Catalog platform hover](2026/11/catalog-platform-hover.md) · Narrow-layout highlight and button sizing.
- [Product README](2026/11/product-readme.md) · Bilingual product pages, installation links and source setup migration.
- [Documentation structure](2026/11/documentation-structure.md) · Bilingual navigation, workflow and evidence verification.
