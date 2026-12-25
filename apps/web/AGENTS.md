# Web workbench

Read the [Web module](../../docs/en/modules/web.md) and the [shared workbench guide](../../packages/music-workbench/AGENTS.md).

- Compose the embedded Classic workbench from a single main entry (`index.html`) using `@any-music/service-client` (`BackendSessionStore`, `BackendAccountRuntime`, `createBackendMusicSources`, `createBackendMediaHttpClient`, `ServerStorageBridge`, `ServerPlaylistCoverCache`, and shared Vue connection/account/QR panels), `app/mount-workbench.ts`, and `platform/configure-web-workbench.ts`.
- `bootstrapWebWorkbench` probes `./api/v1/health` (or the configured server URL). When connected, the standalone Rust backend (`crates/am-web-service`) is authoritative for library, playlists, tags, covers, and Bilibili / NetEase source accounts; browser `localStorage` migration is limited to explicit one-time import (`POST /api/v1/library/import`).
- Keep `BackendSessionStore` bearer tokens and hydrated mirrors in memory only for Web (never persist bearer tokens to `localStorage`); abort in-flight requests, clear state, and remount Classic cleanly on disconnect or session switch.
- Expose desktop-parity Bilibili and NetEase platform selection, QR login, and account switching while keeping media bytes, cookies, and ephemeral URLs out of product snapshots. Keep `externalPlugins` fixed to `'none'`.
- `apps/web` is enforced by `scripts/check-package-boundaries.mjs` alongside `userscript` and `tauri`.
- The standalone Rust backend lives in `crates/am-web-service`. Run `pnpm build:web-service` for the standalone binary and `pnpm check:web:deployment` (with OpenSSL on `PATH`) for the HTTPS subpath smoke check.
- Run `pnpm --filter @any-music/web test`, `pnpm --filter @any-music/web typecheck`, and `pnpm build:web` from the repository root.
