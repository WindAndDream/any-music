---
documentType: change-steps
runtimeScope: repository
status: awaiting-acceptance
---

# Release 0.3.0

[中文](../../../../../zh-cn/变更/验收/2026/12/发布0-3-0.md)

Release the integrated changes from `origin/develop` at `436cff2` through `main`. This minor release adds the standalone Web Classic workbench with local SQLite playlists and ownership preflight, optimizes virtual grid geometry and desktop sidebar motion, fixes sidebar collapse content flashing, compacts Classic section headers with unified top-bar badges, refines song actions dialogs, uses native desktop file dialogs on Tauri, and includes RustSec dependency security updates.

- [x] Synchronize the Userscript and Tauri product versions and set Android `versionCode` to `6`. `pnpm check:release` passed for the prepared manifests.
- [x] Pass local verification on Windows x64 with Node 24.11.1, pnpm 10.23.0 and Rust 1.91.1. Passed `pnpm privacy:setup`, `pnpm check:privacy`, `pnpm check:privacy:history`, `pnpm test`, `pnpm lint`, `pnpm format:check`, `pnpm build` (including `pnpm typecheck`), `pnpm check:native`, `pnpm check:rust:msrv` and `pnpm check:rust:deny`.
- [ ] Open the release PR and obtain candidate CI and acceptance.
- [ ] Merge into `main`, publish its annotated `v0.3.0` tag, verify the GitHub Release and back-merge `main` into `develop`.

Next step is to verify the release PR with the candidate build matrix and record the maintainer's and tester's acceptance for its commit. Installed runtime and device checks remain open.
