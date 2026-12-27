---
documentType: change-steps
runtimeScope: repository
status: in-progress
---

# Multi-platform backend auto-launch, portable packaging, and startup failure feedback

[中文](../../../zh-cn/变更/修改中/多端后端同步启动与便携打包.md)

Ensure every packaged Any Music target can launch and connect to the unified Rust backend (`crates/am-web-service`) smoothly without wasting resources for remote-only users, while preserving the last configured backend endpoint across restarts and surfacing invalid endpoints via a top-of-screen alert on startup.

## Agreed product decisions

- **Desktop and Mobile (`apps/tauri`)**: Embed `am-web-service` in-process as a Rust library crate inside `any-music-tauri` (no external sidecar binary, compliant with Android 10+ and iOS). Automatically start the embedded local backend on launch **only** when the saved mode is managed local backend and no external local backend is already healthy; never start it when the saved endpoint is a remote/cloud or unmanaged external URL. Provide manual start/stop controls in settings.
- **Portable bundle for Web + Userscript + Standalone Backend**: Produce per-OS portable archives (`windows-x64`, `macos-arm64`, `macos-x64`, `linux-x64`) bundling `am-web-service`, `apps/web/dist`, `any-music.user.js`, and cross-platform launch/stop/installer scripts, while retaining standalone `any-music.user.js` for remote-only users.
- **Userscript one-click install / overwrite**: Launch a local HTTP setup page served by `am-web-service` (`/setup/userscript` + `/setup/any-music.user.js`) to bypass browser `file://` restrictions, detect whether Tampermonkey intercepted the `.user.js` navigation (cross-origin takeover / tab closed) vs. rendered raw JS text (same-origin), and redirect users without Tampermonkey to the matching browser extension store.
- **Endpoint persistence & top startup alert**: Persist user-configured backend endpoints (and optional remembered token on Web) immediately on explicit configuration rather than only after a successful connection. Surface startup connection failures in a top-of-screen alert across Desktop, Mobile, Web, and Userscript with the failing URL, classified reason, and quick actions (`Retry` / `Open backend settings`).

## Affected modules and files

- `crates/am-web-service`: API-only local router, single-instance runtime state & graceful stop, browser auto-open flags, local `/setup/userscript` + `/setup/any-music.user.js` installer routes.
- `packages/service-client` & `packages/ui`: Endpoint persistence semantics, backend mode metadata (`managed-local` vs `custom`), optional Web token persistence, structured startup failure diagnostics, and actionable top-of-screen alert component/integration.
- `apps/tauri` (Rust + TS): In-process `am-web-service` lifecycle manager, IPC commands (`start_local_backend`, `stop_local_backend`, `local_backend_status`), mobile permission/boundary registration (`permissions/mobile.toml`, `scripts/check-mobile-boundaries.mjs`), startup sequencing, and top-of-screen failure alert in `App.vue`.
- `apps/web` & `apps/userscript`: Unified startup failure top alert with quick actions, optional remembered token toggle on Web, and userscript metadata/setup integration.
- `scripts/` & release pipeline: Portable bundle builder, cross-platform launch/stop/userscript-installer scripts, and release artifact verification.
- `docs/en/` & `docs/zh-cn/`: Sync module contracts (`web.md`, `tauri/`, `userscript/`) and release documentation.

## Step plan

### Phase 1 — Backend lifecycle primitives, endpoint persistence, and cross-runtime top alert

- [x] **1.1 Add API-only router and userscript setup routes to `crates/am-web-service`**:
  - Export `local_api_router_with_options(port, store, options)` in `crates/am-web-service/src/http.rs` so Tauri (desktop/mobile) and standalone API-only runs do not require `apps/web/dist`.
  - Add `/setup/userscript` (HTML guide + same-origin `.user.js` interception detector + browser-specific Tampermonkey store fallback) and `/setup/any-music.user.js` (`text/javascript` serving the bundled script path).
- [x] **1.2 Add single-instance state, browser opener, and CLI stop support to `crates/am-web-service`**:
  - Write a local runtime state file (PID, bound URL, local stop token) under the service data directory so repeated launches reuse the running instance instead of spawning duplicates.
  - Support CLI flags for portable scripts: `--local-api`, `--userscript <path>`, `--open-web`, `--open-userscript`, and `--stop` (authenticated local loopback shutdown endpoint or clean signal).
  - Add Rust unit/integration tests covering API-only router, setup routes, single-instance reuse, and `--stop`.
- [x] **1.3 Upgrade `packages/service-client` persistence and startup error classification**:
  - Persist explicit endpoint/mode intent (`managed-local` vs `custom` URL) in `BackendSessionStore` so a temporarily unreachable cloud endpoint is preserved across restarts instead of silently falling back to localhost.
  - Support optional `rememberToken` opt-in on Web in `BackendConnectionPanel.vue` and `apps/web/src/app/mount-workbench.ts`.
  - Classify startup failure reasons (unreachable / local backend stopped / auth expired 401 / invalid non-Any-Music endpoint / timeout) with the failing URL included in a structured `startupAlert` state.
- [x] **1.4 Wire unified top-of-screen invalid-endpoint alert across all runtimes**:
  - Add an actionable top-of-screen alert banner/toast (reusing `AppToast` styling tokens in `packages/ui` or `@any-music/service-client/vue`) with `Retry`, `Backend settings`, and `Dismiss` actions.
  - Mount it consistently in `apps/tauri/src/App.vue`, `apps/web/src/App.vue`, and `apps/userscript/src/App.vue`.
  - Add Vitest coverage in `packages/service-client`, `apps/web`, `apps/userscript`, and `apps/tauri`.

### Phase 2 — In-process managed backend for Tauri desktop and mobile

- [x] **2.1 Embed `am-web-service` inside `apps/tauri/src-tauri`**:
  - Add `am-web-service.workspace = true` to `apps/tauri/src-tauri/Cargo.toml` and verify `scripts/check-rust-workspace.mjs`, `cargo deny`, and MSRV (`1.90.0`).
  - Create a `local_backend` Rust module managing an in-process Axum server (`127.0.0.1`, port fallback `8787..=8806`), reusing `app_local_data_dir()` / shared local SQLite path, with graceful shutdown via `tokio::sync::oneshot` on manual stop and `tauri::RunEvent::Exit`.
- [ ] **2.2 Expose IPC commands and mobile capability boundaries**:
  - Register `start_local_backend`, `stop_local_backend`, and `local_backend_status` in `apps/tauri/src-tauri/src/ipc/`.
  - Allow these commands in `apps/tauri/src-tauri/permissions/mobile.toml` and update `scripts/check-mobile-boundaries.mjs` (plus tests) so Android/iOS builds compile and pass offline ACL checks.
- [ ] **2.3 Wire conditional startup & settings controls in `apps/tauri`**:
  - On startup (`apps/tauri/src/main.ts` + `backend-session.ts`), read saved backend config first:
    - If mode is `managed-local`: probe existing local backend; if absent, invoke `start_local_backend` and connect to its returned bound URL.
    - If mode is `custom` (cloud or unmanaged external URL): **do not** start the embedded backend; connect directly to the saved URL and show the top-of-screen alert if invalid/unreachable.
  - Add managed local backend status and Start/Stop toggle controls in `apps/tauri/src/App.vue` / `BackendConnectionPanel.vue` (stopping the embedded backend when switching to a cloud endpoint).
  - Add Rust unit tests and Tauri frontend Vitest tests covering cloud-mode no-autostart, managed-local autostart, port handoff, and graceful shutdown.

### Phase 3 — Portable archives and cross-platform launch/installer scripts

- [ ] **3.1 Author portable scripts and packaging command**:
  - Create cross-platform script templates under `scripts/portable/`:
    - Windows (`.cmd` / optional no-console `.vbs` launcher): Start Web, Install/Update Userscript, Start Backend, Stop Backend.
    - macOS (`.command` with `+x` bit): Start Web, Install/Update Userscript, Start Backend, Stop Backend.
    - Linux (`.sh` with `+x` bit): Start Web, Install/Update Userscript, Start Backend, Stop Backend.
    - Brief `README.txt` noting macOS Gatekeeper / Linux executable-script fallback commands.
  - Add a build script (e.g. `scripts/build-portable-bundle.mjs` and root `package.json` entry) assembling `am-web-service` binary + `apps/web/dist` + `apps/userscript/dist/any-music.user.js` + OS scripts into a `.zip` / `.tar.gz` archive.
- [ ] **3.2 Integrate portable archives with release tooling and tests**:
  - Optionally register portable targets in `scripts/lib/release.mjs` & `scripts/lib/release-artifacts.mjs` (keeping standalone `any-music.user.js` intact) and add Node tests in `scripts/test/` verifying archive layout, permissions, and script references.
- [ ] **3.3 Sync bilingual documentation and prepare acceptance**:
  - Update `docs/en/modules/web.md`, `docs/zh-cn/板块/Web工作台.md`, `docs/en/modules/tauri/`, `docs/zh-cn/板块/Tauri客户端/`, `docs/en/modules/userscript/`, and `docs/zh-cn/板块/油猴脚本/` to document the new startup/packaging contracts.
  - Move this record to `docs/en/changes/acceptance/2026/12/` and its Chinese counterpart once implementation and automated gates pass.

## Targeted verification

- **Phase 1**:
  - `cargo test -p am-web-service --locked`
  - `pnpm --filter @any-music/service-client test && pnpm --filter @any-music/web test && pnpm --filter @any-music/userscript test`
- **Phase 2**:
  - `cargo test -p any-music-tauri --locked`
  - `pnpm --filter @any-music/tauri exec vitest run`
  - `pnpm check:mobile:boundaries && pnpm check:rust:boundaries && pnpm check:native && pnpm check:rust:msrv && pnpm check:rust:deny`
- **Phase 3 & Final gate**:
  - `node --test scripts/test/*.test.mjs`
  - `pnpm format:check && pnpm lint && pnpm typecheck && pnpm test && pnpm build`
  - `pnpm check:privacy && pnpm check:privacy:history`
- **Live acceptance (only when explicitly requested by the user)**:
  - Launch packaged Windows `.exe` in managed-local mode vs. saved-cloud mode (verifying no local backend starts in cloud mode and top alert appears when endpoint is invalid).
  - Run portable archive scripts to start Web on dynamic port, stop backend cleanly, and test `/setup/userscript` in a browser with and without Tampermonkey installed.
  - Verify Android build connects to in-process local backend on loopback.

Next: implement 2.2 to expose `start_local_backend`, `stop_local_backend`, and `local_backend_status` IPC commands and update mobile permission/boundary checks.
