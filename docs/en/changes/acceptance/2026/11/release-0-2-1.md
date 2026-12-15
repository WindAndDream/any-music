---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Release 0.2.1

[中文](../../../../../zh-cn/变更/验收/2026/11/发布0-2-1.md)

Released a patch from `hotfix/catalog-grid-focus` for the [Discover grid focus fix](catalog-grid-focus.md).

- [x] Synchronize the product versions with `pnpm release:prepare 0.2.1 5` and verify them with `pnpm check:release`.
- [x] Pass the local pre-commit gates on Windows x64.
- [x] Candidate `1668f3c` passed the [release build matrix](https://github.com/WindAndDream/any-music/actions/runs/46117793683). [PR #37](https://github.com/WindAndDream/any-music/pull/37) records the independent approval and the maintainer’s Windows acceptance on 2026-11-28.
- [x] Published the annotated tag from merge commit `00e1612`, whose source tree matches the candidate. Verified the [GitHub Release](https://github.com/WindAndDream/any-music/releases/tag/v0.2.1) and the [back-merge to develop](https://github.com/WindAndDream/any-music/pull/38).

Local checks passed for `pnpm privacy:setup`, `pnpm check:privacy`, `pnpm check:privacy:history`, `pnpm test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`, `pnpm check:native`, `pnpm check:rust:msrv` and `pnpm check:rust:deny`. The production build used Node 24.22.1, pnpm 10.23.0 and Rust 1.91.1. A retry succeeded after Windows denied replacement of the previous executable. The rebuilt executable reports 0.2.1.

Accepted on 2026-11-29 for the published release and the recorded Windows hotfix scenario. Installed Userscript coverage passed in [Discover grid focus in installed Userscript](../12/catalog-grid-focus-userscript.md).
