---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web 服务存储锁超时

[English](../../../../../en/changes/acceptance/2026/12/web-service-store-lock-timeout.md)

`am-web-service` 此前对串行化的 `PlaylistStore` 互斥锁等待超时（`crates/am-web-service/src/http.rs`）和 SQLite `busy_timeout`（`crates/am-web-service/src/playlists.rs`）均仅配置为 `250ms`。在发布运行 `50759664006` 的 `windows-2022` 构建机上，`owned_operations_commit_once_and_restore_after_restart` 的两次并发 `POST /api/v1/playlists` 请求中，先拿到锁的 SQLite 事务提交耗时超过 `250ms`，导致第二个请求在等待互斥锁时超时并返回 HTTP `503`（`ServiceError::Busy`），未能等待提交完成后返回 `400`。

- 将 `crates/am-web-service/src/http.rs` 中的 `STORE_LOCK_TIMEOUT` 与 `crates/am-web-service/src/playlists.rs` 中的 `SQLITE_BUSY_TIMEOUT` 从 `250ms` 提高到 `5s`。
- 将 `crates/am-web-service/tests/playlists.rs` 中 `TestService` 的客户端超时从 `3s` 调整为 `10s`，补充 `created.status() == StatusCode::CREATED` 断言，并新增 `concurrent_duplicate_writes_wait_past_brief_sqlite_stall`（持有 `350ms` SQLite 写锁）以稳定复现和回归验证（修复前复现 `503`，修复后通过）。
- 已于 `2026-12-21` 在 Windows x64 上通过 `cargo test -p am-web-service --locked`、`cargo clippy -p am-web-service --all-targets --locked -- -D warnings`、`cargo fmt --all --check`、`pnpm build:web-service`、`cargo test --workspace --locked`、`pnpm check:native`、`pnpm check:rust:msrv`、`pnpm check:rust:deny`、`pnpm test`、`pnpm typecheck`、`pnpm lint`、`pnpm format:check`、`pnpm build`、`pnpm check:privacy` 与 `pnpm check:privacy:history`。
