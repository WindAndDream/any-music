---
documentType: change-acceptance
runtimeScope: repository
status: awaiting-acceptance
---

# Unify Web, Userscript, and Tauri onto the standalone Rust backend

[中文](../../../../zh-cn/变更/验收/2026/12/统一Rust后端服务.md)

## Goal and delivered scope

Unify library, playlists, tags, playback history, covers, and non-Douyin music source accounts/HTTP/media (`bilibili`, `netease`) onto the standalone Rust backend (`crates/am-web-service`) for **Web**, **Userscript**, and **Tauri** (local-first at `http://127.0.0.1:8787` and ready for public HTTPS deployment), while retaining WebView2 exclusively for **Douyin** on Tauri desktop and cleaning up obsolete legacy files.

- **Standalone Rust backend (`crates/am-web-service`)**:
  - Schema v4 (`0004_source_accounts_v4.sql`) adds owner-scoped `source_accounts` and `source_account_credentials` with ChaCha20-Poly1305 encrypted `reqwest_cookie_store::CookieStore` JSON (`crypto.rs`, master key from `AM_WEB_CREDENTIAL_KEY_FILE` or `<db_dir>/credential.key`).
  - Adds `/api/v1/accounts*` (CRUD, pure-HTTP Bilibili & NetEase QR login, account verification, allowlisted account-bound upstream HTTP proxy) and `/api/v1/media/grants*` + `/api/v1/media/{grant_id}` (opaque short-lived Range/206 media stream grants revoked on disable/delete).
  - Supports multi-client local mode (`Sec-Fetch-Site: same-origin` for Web, `X-Any-Music-Client: userscript` for Tampermonkey `GM_xmlhttpRequest`, `X-Any-Music-Client: tauri` + `tauri.localhost` CORS for Tauri) and remote HTTPS mode (RS256 Bearer JWT + optional `AM_WEB_CORS_ORIGINS`).
  - Removed obsolete empty `source_gateway.rs`, `http/sources.rs`, and `remote.html`/`local-playlists.html` static routes.
- **Shared client package (`packages/service-client`)**:
  - Pure-TS transport/API/storage/cover/account/media-grant/music-source layer (`@any-music/service-client`) and shared Vue connection, account settings, account switcher, and QR login components (`@any-music/service-client/vue`).
  - Registered in `scripts/check-package-boundaries.mjs` and `scripts/test/helpers/package-workspace.mjs`.
- **Web (`apps/web`)**:
  - Migrated to `@any-music/service-client`, Bilibili & NetEase desktop-parity platform/account switching, and `@any-music/plugin-tag-management`.
  - Removed obsolete `web-test` WAV fixtures, `server-source-gateway.ts`, duplicated API/bridge modules, and legacy `remote.html` redirect entry.
- **Userscript (`apps/userscript`)**:
  - Connected to local or public HTTPS Rust backend via `gm-service-transport.ts` (`GM_xmlhttpRequest` with `X-Any-Music-Client: userscript`, bypassing host-page CORS and Mixed Content).
  - Updated `vite.config.ts` `@connect` (`127.0.0.1`, `localhost`, `*`) and trimmed `@grant` to storage + `GM_xmlhttpRequest`.
  - Removed obsolete direct-GM Douyin page-bridge/capture/signer, direct GM proxy, and multi-tab GM library storage.
- **Tauri (`apps/tauri`)**:
  - Connected library, playlists, tags, covers, and Bilibili/NetEase accounts & playback to `tauriBackendSession` when the backend is reachable (with native offline fallback), while keeping Douyin exclusively on native WebView2 and preserving native download/file-save capabilities.
  - Updated `apps/tauri/src-tauri/tauri.conf.json` CSP (`media-src` and `connect-src`) to permit `http://localhost:*` and `https:`.

## Automated verification evidence

- `pnpm format && pnpm lint`: passed (0 errors; package boundaries, plugin isolation, plugin VM, mobile boundaries, and `oxlint` all clean).
- `pnpm typecheck`: passed across all 24 workspace packages and Rust `check:rust` (`check:protocol:generated`, `check:rust:boundaries`, `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`).
- `pnpm test`: passed across all `scripts/test/*.test.mjs`, all shared packages (including `@any-music/service-client` and `@any-music/plugin-source-netease`), `apps/tauri` (53 TS test files, 204 Rust unit tests, 24 `am-web-service` tests, 200 protocol differential cases), `apps/userscript` (8 test files, 32 tests), and `apps/web`.
- `pnpm build:web && pnpm build:web-service && pnpm check:web:deployment`: passed (release `am-web-service` over loopback HTTPS subpath `/music/`, Schema v4 health, accounts, library/playlists/covers, cross-owner isolation, downtime `502`, restart recovery).
- `pnpm build:userscript` & `pnpm --filter @any-music/tauri build:frontend`: passed (including `userscriptBundleBoundary` and `themeBundleAudit`).
- `pnpm check:rust:deny` (`advisories ok, bans ok, licenses ok, sources ok`) & `pnpm check:rust:msrv` (Rust `1.90.0`): passed.
- `pnpm check:privacy && pnpm check:privacy:history`: passed (0 findings across 2,478 working-tree files and history).

## Remaining live acceptance

- Live manual verification against running `pnpm start:web:local` (`http://127.0.0.1:8787`) and a future public HTTPS deployment across:
  1. **Web (`apps/web`)**: Bilibili & NetEase QR login, platform switching, search/import/Range playback, playlist/tag/cover persistence across reload and restart.
  2. **Installed Tampermonkey (`apps/userscript/dist/any-music.user.js`)**: connecting to local `http://127.0.0.1:8787` and public HTTPS backend from an arbitrary host page (verifying `@connect` prompt and CORS/Mixed-Content bypass), sharing library and accounts with Web/Desktop.
  3. **Tauri Desktop (`apps/tauri`)**: verifying Bilibili & NetEase + library/playlists/tags sync through `am-web-service` while Douyin continues working via native WebView2.

Next: run live manual acceptance across Web, Tampermonkey, and Tauri desktop when requested by the user.
