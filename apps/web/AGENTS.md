# Web workbench

Read the [Web module](../../docs/en/modules/web.md) and the [shared workbench guide](../../packages/music-workbench/AGENTS.md).

- Compose the embedded workbench with the build-owned Classic root. Keep Web storage, Fetch and source asset URLs under this application.
- The fixture source resolves each stable track identity to its bundled same-origin asset at playback time. Keep bytes and resolved URLs out of storage. Keep external plugin policy set to `none`.
- Browser storage uses the `any-music:web:` namespace. Surface storage exceptions through `AppError` so the workbench can report failed saves.
- The separate `remote.html` entry calls the same-origin playlist service. Keep its bearer and data in memory, cancel requests on disconnection/disposal and discard stale results.
- The Rust loopback launcher serves the same playlist entry at `/local-playlists.html` with a single local SQLite owner. Keep Classic browser storage and the hosted bearer path independent.
- The Web platform composes its optional Rust backend in `crates/am-web-service`. Run `pnpm build:web-service` for the standalone binary.
- Run `pnpm --filter @any-music/web test`, `pnpm --filter @any-music/web typecheck` and `pnpm build:web` from the repository root.
