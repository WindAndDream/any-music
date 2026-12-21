---
documentType: change-steps
runtimeScope: repository
status: awaiting-acceptance
---

# Release 0.3.1

[中文](../../../../../zh-cn/变更/验收/2026/12/发布0-3-1.md)

Release the integrated changes from `origin/develop` at `c907429` through `main`. This patch release smooths desktop sidebar content surface and toolbar transitions by anchoring transition content and publishing motion tokens, and switches desktop Classic settings to a centered `AppDialog` with a dedicated `settings` size while preserving the mobile sheet.

- [x] Synchronize the Userscript and Tauri product versions and set Android `versionCode` to `7`. `pnpm check:release` passed for the prepared manifests.
- [x] Pass local verification on Windows x64 with Node 24.11.1, pnpm 10.23.0 and Rust 1.91.1. Passed `pnpm privacy:setup`, `pnpm check:privacy`, `pnpm check:privacy:history`, `pnpm test`, `pnpm lint`, `pnpm format:check`, `pnpm build` (including `pnpm typecheck`), `pnpm check:native`, `pnpm check:rust:msrv` and `pnpm check:rust:deny`.
- [ ] Open the release PR and obtain candidate CI and acceptance.
- [ ] Merge into `main`, publish its annotated `v0.3.1` tag, verify the GitHub Release and back-merge `main` into `develop`.

Next step is to verify the release PR with the candidate build matrix and record the maintainer's and tester's acceptance for its commit. Installed runtime and device checks remain open.
