---
documentType: change-steps
runtimeScope: repository
status: awaiting-acceptance
---

# Release 0.3.2

[中文](../../../../../zh-cn/变更/验收/2026/12/发布0-3-2.md)

Release the integrated changes from `origin/develop` at `7c56d88` through `main`. This patch release raises `am-web-service` store lock wait and SQLite `busy_timeout` from 250 ms to 5 s with a contention regression test, and polishes desktop sidebar toggle content transitions across empty-state panels, prompt text, remaining content modules and gray surfaces while stabilizing page padding and preventing horizontal scrollbar overflow.

- [x] Synchronize the Userscript and Tauri product versions and set Android `versionCode` to `8`. `pnpm check:release` passed for the prepared manifests.
- [x] Pass local verification on Windows x64 with Node 24.11.1, pnpm 10.23.0 and Rust 1.91.1. Passed `pnpm privacy:setup`, `pnpm check:privacy`, `pnpm check:privacy:history`, `pnpm test`, `pnpm lint`, `pnpm format:check`, `pnpm build` (including `pnpm typecheck`), `pnpm check:native`, `pnpm check:rust:msrv` and `pnpm check:rust:deny`.
- [ ] Open the release PR and obtain candidate CI and acceptance.
- [ ] Merge into `main`, publish its annotated `v0.3.2` tag, verify the GitHub Release and back-merge `main` into `develop`.

Next step is to verify the release PR with the candidate build matrix and record the maintainer's and tester's acceptance for its commit. Installed runtime and device checks remain open.
