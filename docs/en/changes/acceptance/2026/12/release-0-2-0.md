---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Release 0.2.0

[中文](../../../../../zh-cn/变更/验收/2026/12/发布0-2-0.md)

Released the integrated changes from `origin/develop` at `066852a` through `main`. This minor release includes embedded Douyin account and Discover workflows, collection filter history, virtualized lists and automatic skipping of unavailable tracks.

The macOS app now requires macOS 14 or later.

On 2026-11-29 the user approved temporary acceptance for the already published `v0.2.0` release at `072e8e1` with its runtime sign-off still open.

- [x] Synchronize the Userscript and Tauri product versions and set Android `versionCode` to `4`. `pnpm check:release` passed for the prepared manifests.
- [x] Pass local verification on Windows x64 with Node 24.22.1, pnpm 10.23.0 and Rust 1.91.1. Passed `pnpm privacy:setup`, `pnpm check:privacy`, `pnpm check:privacy:history`, `pnpm test`, `pnpm lint`, `pnpm format:check`, `pnpm build` (including `pnpm typecheck`), `pnpm check:native`, `pnpm check:rust:msrv` and `pnpm check:rust:deny`.
- [x] After the [Android compilation fix](../11/android-release-compilation.md), the [candidate build matrix](https://github.com/WindAndDream/any-music/actions/runs/46043745075) passed for `da845c9`. Independent approval is recorded in [PR #34](https://github.com/WindAndDream/any-music/pull/34) for that candidate, whose source tree matches `072e8e1`.
- [x] Merged to `main`, verified the annotated `v0.2.0` tag and [GitHub Release](https://github.com/WindAndDream/any-music/releases/tag/v0.2.0), and verified the [back-merge to develop](https://github.com/WindAndDream/any-music/pull/36).
- [x] Installed-runtime sign-off is superseded by [Release 0.2.1](../11/release-0-2-1.md). `v0.2.1` contains every `v0.2.0` change plus the Discover grid focus hotfix. Its maintainer Windows acceptance and [installed Userscript check](catalog-grid-focus-userscript.md) passed. [Android device and channel checks](../10/android-release.md) track their own scope.

Closed on 2026-12-14 at the user's decision: `v0.2.0` is an outdated release, so the original candidate was not reinstalled for a separate runtime check. Installed-runtime acceptance is owned by the current `v0.2.1` release.
