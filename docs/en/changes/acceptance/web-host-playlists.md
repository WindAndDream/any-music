---
documentType: change-steps
runtimeScope: repository
status: awaiting-acceptance
---

# Web host and private playlists

[中文](../../../zh-cn/变更/验收/Web宿主与私有歌单.md)

`apps/web` is the Web platform entry. The standalone Rust executable in `crates/am-web-service` owns verified actors, private playlist operations, HTTP and SQLite. It uses the root Cargo workspace and shares the v1 routes, storage schema and authentication configuration described in the [Web module](../../modules/web.md#private-remote-playlists). The prior Node service package and its server-only TypeScript exports were removed. See the [A01 ownership inventory](../../modules/web-host-ownership.md).

## Verification

- On 2026-12-02, the worktree based on `2179e3f` was checked on Windows x64. Node.js 24.22.1 and pnpm 10.23.0 drive the JS checks and Rust 1.91.1 is the pinned release compiler.
- `cargo test -p am-web-service --locked` passed 3 loopback tests. These cover bearer verification, ownership, write authorization, rejection of a caller-supplied owner, bounded input, duplicate-name writes and restart. A v1 SQLite fixture created before service startup reopens successfully and a foreign schema stays intact.
- `pnpm --filter @any-music/web test` passed 7 tests, and Web type checking passed. The Windows release executable was launched directly from a test directory with synthetic bindings and completed authenticated creation and listing. The Web build emitted the remote page's relative stylesheet.
- `pnpm check:rust:msrv` passed with Rust 1.90. The dependency audit restricted to the Web crate passed advisories, bans, licenses and sources.
- `pnpm test`, `pnpm build` (including type checking and Clippy), `pnpm check:native`, `pnpm lint`, `pnpm format:check`, `pnpm privacy:setup`, `pnpm check:privacy` and `pnpm check:privacy:history` passed. Relative documentation links and `git diff HEAD --check` passed.
- The [separate Dalek upgrade](plugin-package-audit.md) restored `pnpm check:rust:deny`. With the Web service included, the workspace resolves `curve25519-dalek` 5.1.0 and all four audit checks pass.
- After separating the service branch on 2026-12-02, `cargo test -p am-web-service --locked` (3 tests), `pnpm --filter @any-music/web test` (7 tests), Web typecheck, `pnpm build:web`, `pnpm build:web-service` and `pnpm check:rust:msrv` passed on Windows x64. Both HTML entries reference emitted relative assets and the service binary builds with the revised lockfile.

## Pending HTTPS acceptance

Deploy the static output and the Rust binary using the [Web deployment settings](../../modules/web.md#deployment). Use an actual identity provider and two test accounts mapped to distinct service-local users. Use test playlist names and record results without token or account contents.

- [ ] Open `remote.html`. Create and list a different playlist with each account. Reconnect as the other account and confirm each account sees only its own playlist.
- [ ] Let an issued access token expire and verify that the API returns `401`. Reconnect with a fresh access token and confirm that the account's playlists reappear.
- [ ] Restart the Rust service with the same SQLite file. Reconnect as both accounts and check that each account sees its saved playlist.
- [ ] On the same HTTPS origin, open `index.html`, play the bundled track and verify that a locally saved playlist survives a reload while the service is stopped.

## Commit and PR boundaries

Each PR targets `develop`. Integrate the [Rust audit fix](https://github.com/WindAndDream/any-music/pull/41), then review the checkout policy, the standalone Web entry and the service in order. The local topic branches build on that sequence. Wait for independent review and current CI before each merge.

| Topic branch                       | Scope                                                                    |
| ---------------------------------- | ------------------------------------------------------------------------ |
| `fix/existing-checkout-policy`     | Root guide and bilingual Git Flow policy                                 |
| `feature/web-first-workbench-flow` | Standalone Classic app, shared runtime token, theme build and tests      |
| `feature/web-private-playlists`    | A01 inventory, Rust service and tests, `remote.html` and deployment docs |
