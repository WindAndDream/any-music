---
documentType: change-steps
runtimeScope: repository
status: awaiting-acceptance
---

# Dynamic port fallback for unified Rust backend

[中文](../../../../zh-cn/变更/验收/2026/12/后端动态端口顺延.md)

Automatically fall back to the next available port when the default backend port (`8787`) is already in use, and let Web/Tauri/Userscript clients discover the shifted local backend port automatically.

## Implemented changes

- [x] Added `PortPreference` and `bind_listener` in `crates/am-web-service/src/config.rs` (`DEFAULT_PORT = 8787`, `DEFAULT_PORT_FALLBACK_SPAN = 20`):
  - When `AM_WEB_PORT` is unset (or blank), sequentially tries `8787..=8806` on port-unavailable errors (`AddrInUse`, plus Windows non-privileged reserved-port `PermissionDenied`) and falls back to an OS-assigned ephemeral port (`:0`) if the entire window is occupied.
  - When `AM_WEB_PORT=0` is set explicitly, binds an OS-assigned ephemeral port directly.
  - When a non-zero `AM_WEB_PORT` is set explicitly, keeps strict binding without silent port shifting.
- [x] Updated `crates/am-web-service/src/main.rs` so `--local` and remote modes log the actual bound port, emit a stderr notice when default port `8787` shifts, and pass the actual bound port to `local_workbench_router_with_options` so `Host` header validation (`127.0.0.1:<port>` / `localhost:<port>`) stays aligned.
- [x] Added concurrent loopback port-fallback discovery (`8787..=8806`, restricted to `mode === 'local-service'`) in `@any-music/service-client` (`createBackendSessionStore`) and enabled `autoDiscoverLocalPort: true` in Tauri (`apps/tauri`), Userscript (`apps/userscript`), and Web (`apps/web`).
- [x] Updated module contracts in `docs/en/modules/web.md` and `docs/zh-cn/板块/Web工作台.md`.

## Automated verification

- `cargo test -p am-web-service --locked` — passed (including 5 new tests in `crates/am-web-service/tests/port_fallback.rs` covering env parsing, sequential port shift, full-window ephemeral fallback, strict explicit port + `AM_WEB_PORT=0`, and `Host` validation on shifted ports).
- `cargo fmt --all --check` and `cargo clippy -p am-web-service --all-targets --locked -- -D warnings` — passed.
- `pnpm build:web`, `pnpm build:web-service`, `pnpm check:web:deployment` (with OpenSSL on `PATH`) — passed.
- `pnpm --filter @any-music/service-client test` (3/3), `pnpm --filter @any-music/web test` (1/1), `pnpm --filter @any-music/userscript test` (32/32), `pnpm --filter @any-music/tauri exec vitest run` (450/450) — passed.
- `pnpm --filter @any-music/service-client typecheck`, `pnpm --filter @any-music/web typecheck`, `pnpm --filter @any-music/userscript typecheck`, `pnpm --filter @any-music/tauri exec vue-tsc --noEmit -p tsconfig.json` — passed.
- `pnpm lint` and `pnpm format:check` — passed (0 errors).

## Live backend check (port-occupied)

- Occupied `127.0.0.1:8787` with a temporary TCP listener and launched `target/release/am-web-service.exe --local apps/web/dist` against a temporary SQLite file without `AM_WEB_PORT`:
  - `stderr`: `Port 8787 is unavailable; switched to http://127.0.0.1:8788/.`
  - `stdout`: `Any Music local backend is available at http://127.0.0.1:8788/`
  - Verified `GET /api/v1/health` (`Sec-Fetch-Site: same-origin` and `X-Any-Music-Client: tauri`) returned `200`, `GET /` returned `307 -> /index.html`, and `GET /index.html` returned `200`. Cleaned up all temporary listeners, processes, and files afterward.

## Remaining live acceptance

- Manually occupy port `8787`, start `pnpm start:web:local`, and verify Tauri desktop and installed Tampermonkey auto-discover `http://127.0.0.1:8788` on startup.
