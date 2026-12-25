---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web service store lock timeout

[中文](../../../../../zh-cn/变更/验收/2026/12/Web服务存储锁超时.md)

`am-web-service` previously waited only `250ms` for its serialized `PlaylistStore` mutex (`crates/am-web-service/src/http.rs`) and SQLite `busy_timeout` (`crates/am-web-service/src/playlists.rs`). During release run `50759664006` on `windows-2022`, one of the two concurrent `POST /api/v1/playlists` writes in `owned_operations_commit_once_and_restore_after_restart` held the store lock across its SQLite commit for longer than `250ms`, causing the second request to time out with HTTP `503` (`ServiceError::Busy`) instead of waiting for the commit and returning `400`.

- Raised `STORE_LOCK_TIMEOUT` in `crates/am-web-service/src/http.rs` and `SQLITE_BUSY_TIMEOUT` in `crates/am-web-service/src/playlists.rs` from `250ms` to `5s`.
- Raised the `TestService` client timeout in `crates/am-web-service/tests/playlists.rs` from `3s` to `10s`, asserted `created.status() == StatusCode::CREATED`, and added `concurrent_duplicate_writes_wait_past_brief_sqlite_stall` holding a `350ms` SQLite write lock to deterministically verify the fix (reproduced `503` before the fix; passes after).
- Verified on Windows x64 (`2026-12-21`) with `cargo test -p am-web-service --locked`, `cargo clippy -p am-web-service --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `pnpm build:web-service`, `cargo test --workspace --locked`, `pnpm check:native`, `pnpm check:rust:msrv`, `pnpm check:rust:deny`, `pnpm test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`, `pnpm check:privacy`, and `pnpm check:privacy:history`.
