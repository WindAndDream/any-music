---
documentType: change-steps
runtimeScope: repository
status: temporary-accepted
---

# Release 0.2.0

[中文](../../../zh-cn/变更/临时验收/发布0-2-0.md)

Released the integrated changes from `origin/develop` at `066852a` through `main`. This minor release includes embedded Douyin account and Discover workflows, collection filter history, virtualized lists and automatic skipping of unavailable tracks.

The macOS app now requires macOS 14 or later.

On 2026-11-29 the user approved temporary acceptance for the already published `v0.2.0` release at `072e8e1` with its runtime sign-off still open.

- [x] Synchronize the Userscript and Tauri product versions and set Android `versionCode` to `4`. `pnpm check:release` passed for the prepared manifests.
- [x] Pass local verification on Windows x64 with Node 24.22.1, pnpm 10.23.0 and Rust 1.91.1. Passed `pnpm privacy:setup`, `pnpm check:privacy`, `pnpm check:privacy:history`, `pnpm test`, `pnpm lint`, `pnpm format:check`, `pnpm build` (including `pnpm typecheck`), `pnpm check:native`, `pnpm check:rust:msrv` and `pnpm check:rust:deny`.
- [x] After the [Android compilation fix](../acceptance/android-release-compilation.md), the [candidate build matrix](https://github.com/WindAndDream/any-music/actions/runs/46043745075) passed for `da845c9`. Independent approval is recorded in [PR #34](https://github.com/WindAndDream/any-music/pull/34) for that candidate, whose source tree matches `072e8e1`.
- [x] Merged to `main`, verified the annotated `v0.2.0` tag and [GitHub Release](https://github.com/WindAndDream/any-music/releases/tag/v0.2.0), and verified the [back-merge to develop](https://github.com/WindAndDream/any-music/pull/36).
- [ ] Recover or record the maintainer and tester’s installed-runtime acceptance for that candidate. Record installed artifact and scenarios exercised. [Android device and channel checks](../acceptance/android-release.md) track their own scope.

Next: attach the original candidate’s installed-runtime sign-off if available. For any required scenarios without evidence, check the matching published artifacts and record actual outcomes.
