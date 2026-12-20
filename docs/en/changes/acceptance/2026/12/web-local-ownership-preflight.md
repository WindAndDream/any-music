---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web local ownership preflight

[中文](../../../../../zh-cn/变更/验收/2026/12/Web本地归属预检.md)

Verified on 2026-12-02 with synthetic fixtures for the local Web Classic library and the Rust SQLite playlist service. Multi-user switching, migration writes, data merging, synchronization and public HTTPS are future work. [Ownership rules and how to run the checks](../../../../modules/web-host-ownership.md#read-only-migration-preflight).

## Data boundary and result

- Classic scopes the snapshot to the browser profile and origin. The existing library profile ID identifies the stored snapshot. Playlist membership is an ordered list of library track IDs. Imported author credits remain attribution. The diagnostic reads the original value once and reports missing profiles, malformed or unsupported snapshots, duplicate identities, dangling references and invalid custom recipes.
- SQLite v1 has explicit row owners and stores summaries. The standalone offline command reports missing or empty files, the installation's summaries, blank owners, conflicting owners, corrupt or unsupported files and unsettled sidecars.
- The reports use fixed codes and counts. Fixtures compare all localStorage entries and all database-directory filenames and bytes before and after, including a closed WAL database. An absent source stays absent.
- Tauri and Userscript were reviewed at the shared library contract and runtime storage injection boundary. Their application code was outside the implementation scope.

## Verification

Windows x64, working tree based on `e52fb1b`, Node.js 24.11.1, pnpm 10.23.0 and Rust 1.91.1.

| Command                                                                                                       | Result                                                                             |
| ------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `pnpm --filter @any-music/web test`                                                                           | Passed 21 tests, including 13 browser preflight tests in jsdom.                    |
| `pnpm --filter @any-music/music-workbench test local-music-library-repository use-local-music-library`        | Passed 26 shared library regressions.                                              |
| `pnpm --filter @any-music/web typecheck`, `pnpm --filter @any-music/music-workbench typecheck`                | Both passed.                                                                       |
| `cargo test -p am-web-service --locked`                                                                       | Passed 8 integration tests, including 4 preflight command tests.                   |
| `cargo clippy -p am-web-service --all-targets --locked -- -D warnings`, `cargo fmt -p am-web-service --check` | Both passed.                                                                       |
| `pnpm build:web`, `pnpm build:web-service`                                                                    | Both passed. Vite reported the large Classic entry chunk (about 2.50 MB minified). |
| `pnpm check:native`, `pnpm check:rust:msrv`, `pnpm check:rust:deny`                                           | All passed. Cargo deny reported duplicate dependency version warnings.             |

Live Chrome and real user data were outside this synthetic acceptance.

`pnpm privacy:setup` and `pnpm check:privacy` passed. Targeted Oxlint and Oxfmt checks and `git diff --check` passed. Verified 86 local links and anchors across the bilingual module and change pages.

## Decisions before migration

Select the destination user ID, the authoritative store and the explicit mapping from each Classic browser profile and local SQLite installation. Decide whether to keep summaries independent or map them to playable playlists through explicit confirmation. Resolve missing ownership, conflicting rows and broken references before proceeding. Verify backups, stopped writers, dry-run counts, restart and rollback against versioned inputs before authorizing a write. [Local users plan](../../../../plans/future/local-users.md).
