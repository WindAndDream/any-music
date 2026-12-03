---
documentType: documentation-index
runtimeScope: repository
---

# Change acceptance

[中文](../../../zh-cn/变更/验收/文档索引.md)

Check the applicable real-world scenarios for each implemented scope. Each page records its own evidence, open cases and next action. Use [temporary acceptance](../temporary-acceptance/README.md) only after the user's explicit approval of an incomplete scope.

## Awaiting acceptance

| Scope                                                       | Next check                                                            |
| ----------------------------------------------------------- | --------------------------------------------------------------------- |
| [Userscript themes](theme-userscript.md)                    | Current installed production bundle and physical input                |
| [Windows themes](theme-windows.md)                          | Physical input and real system dialogs                                |
| [Android themes](theme-android.md)                          | Broader devices, configurations and longer sessions                   |
| [Library virtual lists](virtual-library-lists.md)           | Individual consumer check before staging or production activation     |
| [Catalog virtual lists](virtual-catalog-lists.md)           | Real paging, input and Windows host/child handoff                     |
| [Desktop plugins](desktop-plugin-delivery.md)               | Renew exact target admission and verify actual installer registration |
| [Desktop source authentication](desktop-source-gateways.md) | Live declarative gateway and account-bound pagination                 |
| [Android release](android-release.md)                       | Signed-release transport, physical minimum-device and channel checks  |
| [Android audio and playback](android-audio.md)              | Ducking, calls, physical routes and broader devices                   |

## Passed

- [PR branch preflight](pr-branch-preflight.md) · Topic names are checked before committing. The guide covers PR ancestry and scope.
- [Plugin package dependency audit](plugin-package-audit.md) · Patched Dalek dependency, strict signature tests and root Rust audit.
- [Documentation structure](documentation-structure.md) · Bilingual navigation, workflow and evidence verification.
- [Product README](product-readme.md) · Bilingual product pages, installation links and source setup migration.
- [Release 0.2.1](release-0-2-1.md) · Candidate, Windows hotfix acceptance, publication and back-merge.
- [Android release compilation](android-release-compilation.md) · Required native CI and both Android ABIs package successfully.
- [Windows Discover grid focus](catalog-grid-focus.md) · Bilibili results, Track Actions and return to Discover.
- [Windows Listen Later operator toggle](operator-list-jump.md) · Scroll position stays stable in development and production builds.
- [Studio interface retirement](retire-studio-ui.md) · Removal and stored preference fallback.
- [Discover favorite button](catalog-favorite-label.md) · Short label and batch action.
- [Catalog platform hover](catalog-platform-hover.md) · Narrow-layout highlight and button sizing.
- [First Web workbench flow](web-first-workbench-flow.md) · Chrome audio signal, playlist save and replay after a full reload.
- [Rust Web playlist service](web-host-playlists.md) · Local synthetic bearer checks, private playlists and SQLite restart.
- [Web local SQLite workbench](web-local-sqlite.md) · Local Chrome creates and restores a SQLite playlist after reload and service restart.
- [Web local ownership preflight](web-local-ownership-preflight.md) · Synthetic Classic and SQLite checks verify current ownership and preserve source data.
- [Web product storage isolation](web-product-storage-isolation.md) · Classic writes and remount, SQLite process restart and runtime storage adapter checks with synthetic data.
- [Web Classic local playlist editing](web-classic-local-playlist-editing.md) · Rename, reorder, remove and replay after reloading the local build in Chrome.
- [Web HTTPS deployment smoke check](web-https-smoke.md) · Release assets, private playlists and SQLite restart on a loopback HTTPS subpath.
