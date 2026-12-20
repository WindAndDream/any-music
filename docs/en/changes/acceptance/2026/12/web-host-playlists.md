---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web host and private playlists

[中文](../../../../../zh-cn/变更/验收/2026/12/Web宿主与私有歌单.md)

`apps/web` is the Web platform entry. The standalone Rust executable in `crates/am-web-service` owns verified actors, private playlist operations, HTTP and SQLite. It uses the root Cargo workspace and shares the v1 routes, storage schema and authentication configuration described in the [Web module](../../../../modules/web.md#private-remote-playlists). The prior Node service package and its server-only TypeScript exports were removed. See the [A01 ownership inventory](../../../../modules/web-host-ownership.md).

## Automated verification

- On 2026-12-02, the worktree based on `2179e3f` was checked on Windows x64. Node.js 24.22.1 and pnpm 10.23.0 drive the JS checks and Rust 1.91.1 is the pinned release compiler.
- `cargo test -p am-web-service --locked` passed 3 loopback tests. These cover bearer verification, ownership, write authorization, rejection of a caller-supplied owner, bounded input, duplicate-name writes and restart. A v1 SQLite fixture created before service startup reopens successfully and a foreign schema stays intact.
- `pnpm --filter @any-music/web test` passed 7 tests, and Web type checking passed. The Windows release executable was launched directly from a test directory with synthetic bindings and completed authenticated creation and listing. The Web build emitted the remote page's relative stylesheet.
- `pnpm check:rust:msrv` passed with Rust 1.90. The dependency audit restricted to the Web crate passed advisories, bans, licenses and sources.
- `pnpm test`, `pnpm build` (including type checking and Clippy), `pnpm check:native`, `pnpm lint`, `pnpm format:check`, `pnpm privacy:setup`, `pnpm check:privacy` and `pnpm check:privacy:history` passed. Relative documentation links and `git diff HEAD --check` passed.
- The [separate Dalek upgrade](plugin-package-audit.md) restored `pnpm check:rust:deny`. With the Web service included, the workspace resolves `curve25519-dalek` 5.1.0 and all four audit checks pass.
- After separating the service branch on 2026-12-02, `cargo test -p am-web-service --locked` (3 tests), `pnpm --filter @any-music/web test` (7 tests), Web typecheck, `pnpm build:web`, `pnpm build:web-service` and `pnpm check:rust:msrv` passed on Windows x64. Both HTML entries reference emitted relative assets and the service binary builds with the revised lockfile.
- The release builds and `pnpm check:web:deployment` passed again on 2026-12-02. See the [automated deployment results](web-https-smoke.md).

## Local browser acceptance

On 2026-12-02, the agreed development acceptance used Chrome 158 with both release pages served from the same loopback HTTP origin under `/music/`. Chrome reported a secure context for the loopback address. The Rust release executable used two synthetic subjects and a temporary SQLite file.

- In `remote.html`, A and B each created a playlist (`201`). Both reconnected and saw only their own playlist (`200`). Disconnecting cleared the displayed rows before switching accounts.
- A short-lived token first returned `200`. Reusing it after expiry returned `401` and the page displayed the expired sign-in message. A fresh token returned `200` and restored A's playlist.
- After stopping and restarting the Rust executable with the same SQLite file, both subjects reconnected and saw only their saved playlist (`200`).
- With the Rust service stopped and its route returning `502`, the same-origin `index.html` opened Classic. The bundled track returned `206`, played to the end at 2 seconds and produced nonzero decoded audio (RMS 0.109, peak 0.153). The local playlist showed the saved track after a full reload and played it again to the end.

The local development checks passed. The browser also requested `favicon.ico` and received `404`. Playback and playlist checks completed.

## Local delivery and future HTTPS

On 2026-12-02 the user selected local browser delivery with SQLite. The synthetic-account checks above document the existing bearer path. The [local SQLite workbench](web-local-sqlite.md) has its own launch and browser checks. Public TLS, real accounts and issuer renewal, service restart and the outage scenario are in the [future HTTPS plan](../../../../plans/future/web-deployed-https-acceptance.md).

## Commit and PR boundaries

The [Rust audit fix](https://github.com/WindAndDream/any-music/pull/41) is in `develop`. The checkout policy, standalone Web entry and private playlist service follow in that order. The Classic edit fix builds on the standalone entry, the HTTPS smoke check builds on the service, and the local launcher uses both the Web entry and playlist service. Each PR targets `develop` and requires independent review and current CI.

| Topic branch                             | Scope                                                                    |
| ---------------------------------------- | ------------------------------------------------------------------------ |
| `fix/existing-checkout-policy`           | Root guide and bilingual Git Flow policy                                 |
| `feature/web-first-workbench-flow`       | Standalone Classic app, shared runtime token, theme build and tests      |
| `feature/web-private-playlists`          | A01 inventory, Rust service and tests, `remote.html` and deployment docs |
| `fix/web-classic-local-playlist-editing` | Classic playlist persistence and the second bundled track                |
| `feature/web-https-smoke`                | Automated loopback HTTPS check                                           |
| `feature/web-local-sqlite` (proposed)    | Local launcher, SQLite browser verification and future HTTPS handoff     |

The December 2, 2026 acceptance was recorded on `codex/web-deployed-https-acceptance` before the changes were split into review batches.
