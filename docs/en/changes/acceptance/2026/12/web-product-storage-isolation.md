---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web product storage isolation

[中文](../../../../../zh-cn/变更/验收/2026/12/Web产品存储隔离.md)

Verified on 2026-12-03 against the working tree based on `e52fb1b`, on Windows x64 with Node.js 24.11.1, pnpm 10.23.0 and Rust 1.91.1. The agreed scope was synthetic Web writes and recovery, plus a Tauri desktop and Tampermonkey storage adapter review. The review found no cross-runtime reads or writes in normal startup or the tested playlist operations. Changes add verification and document the existing storage contracts. [Runtime ownership](../../../../modules/web-host-ownership.md#product-storage-by-runtime).

## Web Classic

The DOM fixture mounts the production workbench, creates a playlist, renames it and immediately remounts with the same browser storage. Classic restores the same playlist ID and new name. Reads and writes use Web-prefixed keys. Synthetic desktop, manager and unscoped entries retain the same bytes, and the workflow sends no API requests. Startup uses the injected browser storage. The portable playlist import requires a user-selected file.

## Web SQLite

The local playlist page lists and creates summaries through the same-origin API without accessing browser storage. The Rust integration test recreates the loopback router and store over the same SQLite file. A separate automated HTTP check starts the debug service executable with `--local apps/web/dist` and a temporary `AM_WEB_DATABASE_FILE`, using a loopback port. Both built entry URLs returned `200`. The create request returned `201`. A second process on the same database returned `200` and the identical summary, including ID, description and creation time. A neighboring synthetic `product.json` retained its original bytes. The SQLite surface currently provides summary listing and creation. Classic editing uses its browser library.

## Tauri desktop and Tampermonkey

Both adapters provide `StableValueStorage` to the same library repository. Tauri uses its renderer and native snapshot mirrors. Tampermonkey uses its script manager's GM generations. The adapter tests use mock IPC or GM and exercise reads, commits and recovery within their respective boundaries.

## Commands and results

| Command                                                                                                                                     | Result                                                                                            |
| ------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `pnpm --filter @any-music/web test`                                                                                                         | Passed 22 tests in jsdom/Node.                                                                    |
| `cargo test -p am-web-service --locked`                                                                                                     | Passed 8 integration tests covering loopback restart, database ownership and read-only preflight. |
| `node --input-type=module` with a synthetic HTTP fixture, launching `target/debug/am-web-service.exe --local apps/web/dist` twice           | Passed the independent process restart check.                                                     |
| `pnpm --filter @any-music/music-workbench test local-music-library-repository use-local-music-library storage-repository-keys`              | Passed 30 shared library and storage contract tests.                                              |
| `pnpm --filter @any-music/tauri exec vitest run test/platform/product-storage.test.ts`                                                      | Passed 14 adapter tests.                                                                          |
| `pnpm --filter @any-music/userscript exec vitest run --config vitest.config.ts test/platform/product-storage.test.ts`                       | Passed 17 adapter tests.                                                                          |
| `pnpm --filter @any-music/web typecheck`, `pnpm --filter @any-music/music-workbench typecheck`                                              | Both passed.                                                                                      |
| `pnpm build:web`, `pnpm build:web-service`                                                                                                  | Both passed. Vite warned about the 2,504.43 kB minified Classic chunk.                            |
| `node scripts/check-package-boundaries.mjs`, `pnpm exec oxlint apps/web/test/workbench-flow.test.ts apps/web/test/remote-playlists.test.ts` | Both passed.                                                                                      |
| `pnpm check:privacy`, targeted `pnpm exec oxfmt --check`, `git diff --check`                                                                | Passed the working-tree privacy scan, changed-file formatting and diff whitespace checks.         |

This acceptance covers synthetic fixtures and code paths. Real browser refresh, installed Tauri/Tampermonkey behavior and real product data were outside the requested scope. The repository-wide pre-commit gates remain for an authorized commit.
