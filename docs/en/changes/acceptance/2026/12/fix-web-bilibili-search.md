---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# Fix Web Bilibili search empty results and NaN page count

[中文](../../../../zh-cn/变更/验收/2026/12/修复Web端哔哩哔哩搜索异常.md)

## Goal and delivered scope

Fix Discover Bilibili search on Web returning `0 首已加载 · NaN 页内容` with no tracks, and audit other platforms' search flows for the same failure mode.

- **Standalone Rust backend (`crates/am-web-service/src/service/account_service.rs`, `crates/am-web-service/src/http/static_files.rs`)**:
  - Bootstrap and persist Bilibili `buvid3` / `buvid4` cookies via `GET /x/frontend/finger/spi` with `Referer: https://www.bilibili.com/` during Bilibili QR login verification and lazily before proxied Bilibili HTTP requests for accounts saved before this fix.
  - Default `Referer: https://www.bilibili.com/` in `proxy_http` (when not explicitly provided by the caller) and `probe_bilibili_identity` for Bilibili accounts.
  - Set `Cache-Control: no-store` on `/` and `/index.html` in local static serving so rebuilt Web assets are picked up immediately on refresh.
  - Allow Tauri dev renderer origins (`http://127.0.0.1:21420`, `http://localhost:21420`) alongside `tauri.localhost` in local `am-web-service` CORS and `X-Any-Music-Client: tauri` authentication so `pnpm dev:tauri` connects to the local backend instead of falling back offline.
- **Tauri native HTTP (`apps/tauri/src-tauri/src/network/http.rs`)**:
  - Bootstrap and persist Bilibili `buvid3` / `buvid4` cookies via `GET https://api.bilibili.com/x/frontend/finger/spi` routed through `send_routed` (preserving proxy routing and cancellation) and default `Referer: https://www.bilibili.com/` for standalone/offline desktop and mobile Bilibili requests.
- **Bilibili source adapter (`packages/plugin-source-bilibili/src/bilibili-api.ts`, `packages/plugin-source-bilibili/src/bilibili-plugin.ts`)**:
  - Send `Referer: https://www.bilibili.com/` on `BilibiliApi` requests (Bilibili's `/x/web-interface/wbi/search/type` returns `{ code: 0, data: { v_voucher } }` when either `buvid3` or `Referer` is absent).
  - Detect non-empty `data.v_voucher` risk-control payloads as `MusicSourceError('rate-limited')` and reject non-object `data` as `invalid-response`.
  - Validate positive/non-negative integer pagination fields (`page`, `pagesize`, `numResults`, and `result` array shape) across Bilibili search and listing endpoints so missing fields fail explicitly instead of yielding `pageNumber: undefined`.
- **Shared catalog pipeline (`packages/music-workbench/src/features/music-sources/use-track-catalog.ts`)**:
  - Reject any `TrackPage` whose `pageNumber` is not a positive safe integer with `AppError('invalid-response')`, preventing `loadedPageCount` from ever becoming `NaN`.
- **Cross-platform audit**:
  - **NetEase Cloud Music (`packages/plugin-source-netease`)**: `NeteaseApi` already sends `Referer`/`Origin`, `am-web-service` already seeds NetEase visitor cookies during QR login, and `NeteaseMusicSourcePlugin.search()` uses a local integer `page` counter while strictly validating `songCount` and `songs[]`.
  - **Douyin (`packages/plugin-source-douyin`)**: desktop-only; uses a local integer `pageNumber` counter and strictly validates `data[]`, `verify_check`, and terminal statuses.
  - **External native catalogs (`native-catalog-source.ts`)**: desktop-only (`externalPlugins: 'none'` on Web); strictly validates `page.pageNumber === pageNumber`.

## Automated verification evidence

- `pnpm --filter @any-music/plugin-source-bilibili test`: 6 files, 81 passed (including `Referer` header, `v_voucher` → `rate-limited`, and malformed search pagination → `invalid-response`).
- `pnpm --filter @any-music/music-workbench test`: 71 files, 613 passed (including invalid `pageNumber` guard keeping `loadedPageCount === 0`).
- `pnpm --filter @any-music/service-client test`: 1 file, 2 passed.
- `pnpm --filter @any-music/web test`: 1 file, 1 passed.
- `cargo test -p am-web-service --locked`: 25 passed (including `bilibili_proxy_bootstraps_and_persists_buvid_cookies_for_search`).
- `pnpm format:check`, `pnpm lint`, package `typecheck` (`plugin-source-bilibili`, `music-workbench`, `service-client`, `web`), `cargo fmt --check`, `cargo clippy -p am-web-service --all-targets --locked -- -D warnings`, `pnpm build:web`, and `pnpm build:web-service`: all passed.
- Isolated end-to-end release binary check (`target/release/am-web-service.exe` on temporary SQLite DB): verified `/index.html` `Cache-Control: no-store`, Bilibili search page 1 & page 2 (`page: 1/2`, `items: 30`, `v_voucher: false`) without caller `Referer`, persisted `buvid3`/`buvid4` across restart (`page: 1`, `items: 30`, `v_voucher: false`), and NetEase search (`songCount: 276`, `items: 30`).

## Remaining live acceptance

- Live Web UI verification against `pnpm start:web:local`: search Bilibili and NetEase in Discover with signed-in accounts and confirm real tracks load with valid page counts and playable Range audio.

Next: run live Discover search check in Web when requested by the user.
