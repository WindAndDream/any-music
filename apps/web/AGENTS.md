# Web workbench

Read the [Web module](../../docs/en/modules/web.md) and the [shared workbench guide](../../packages/music-workbench/AGENTS.md).

- Compose the embedded Classic workbench from a single main entry (`index.html`) using `app/` (`runtime-mode.ts`, `mount-workbench.ts`), `api/` (pure TS HTTP clients with no Vue dependency), `platform/` (`configure-web-workbench.ts`, `web-storage.ts`, `server-storage-bridge.ts`, `session-store.ts`, `playlist-cover-cache.ts`, `same-origin-media-http.ts`), and `features/` (`music-sources/`, `plugins/`, `server-connection/`).
- `bootstrapWebWorkbench` probes `./api/v1/health` to select `standalone`, `local-service`, or `remote-service`. In server modes, the backend database is authoritative: hydrate before mount, serialize writes through `ServerStorageBridge` with optimistic revision checks, and keep browser `localStorage` migration to explicit one-time import (no bidirectional sync).
- Keep `WebSessionStore` bearer tokens and hydrated mirrors in memory only (never persist bearer tokens to `localStorage`); abort in-flight requests, clear state, and remount Classic cleanly on disconnect or session switch.
- The built-in test source resolves each stable track identity to its bundled same-origin asset at playback time. Keep media bytes and ephemeral URLs out of storage. Keep `externalPlugins` fixed to `'none'`. Server-backed sources use the bounded read-only `server-source-gateway.ts` adapter.
- Legacy `remote.html` (and `--local`'s `/local-playlists.html`) serves only a lightweight compatibility redirect/guide into the unified Classic entry (`./index.html` or `./index.html?connect=remote`).
- `apps/web` is enforced by `scripts/check-package-boundaries.mjs` alongside `userscript` and `tauri`.
- The Web platform composes its independently deployable Rust backend in `crates/am-web-service`. Run `pnpm build:web-service` for the standalone binary and `pnpm check:web:deployment` (with OpenSSL on `PATH`) for the HTTPS subpath smoke check.
- Run `pnpm --filter @any-music/web test`, `pnpm --filter @any-music/web typecheck`, and `pnpm build:web` from the repository root.
