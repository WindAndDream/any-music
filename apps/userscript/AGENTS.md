# Production Userscript

This package composes runtime capabilities. Shared panels belong to `packages/ui`, shared backend transport/accounts/UI belong to `packages/service-client`, and source protocols belong to `packages/plugin-source-*`. Read the root guide, then use the boundaries below.

This guide applies only to Tampermonkey. Read [Userscript Development](../../docs/en/modules/userscript/development.md) and use `$any-music-userscript-runtime` for platform integration.

- `main.ts` retains only keyboard boundaries and the framework-free launcher. Vue, Pinia, styles, backend session bootstrap, and feature state load through `bootstrap-userscript-app.ts` on first expansion. Hiding preserves playback/downloads; actual disposal cleans up sessions.
- `App.vue` composes `MusicSourceWorkbench` alongside `@any-music/service-client/vue` (`BackendConnectionPanel`, `BackendAccountSettingsPanel`, `BackendAccountSettingsOverlay`, `BackendAccountSwitchDialog`) for desktop-parity Bilibili & NetEase platform/account management and local/cloud backend configuration.
- `GM_*` appears only in `src/platform`. Preserve `*://*/*` and `@noframes` metadata. Keep `@grant` trimmed to `GM_getValue`, `GM_setValue`, `GM_deleteValue`, `GM.getValue`, `GM.setValue`, `GM.deleteValue`, and `GM_xmlhttpRequest`, and keep `@connect` allowing `127.0.0.1`, `localhost`, and `*` so users can connect both local (`http://127.0.0.1:8787`) and public cloud HTTPS Rust backends.
- All backend API and Range media requests go through `src/platform/http/gm-service-transport.ts` (`GM_xmlhttpRequest` with `X-Any-Music-Client: userscript` header, bypassing host-page CORS and Mixed Content). Persist only the configured backend URL and optional Bearer token in GM storage (`any-music:userscript:backend-config:v1`); keep authoritative library, playlists, tags, covers, and encrypted source cookies in `crates/am-web-service`.
- Inject inline shared styles into Shadow Root without polluting the host. Keep `externalPlugins` fixed to `'none'`.
- Only development `index.html` loads `platform/dev` GM doubles; production must not import them. Browser inspection follows the root explicit-request rule.
- For explicitly requested real-GM iteration, run `pnpm setup:userscript` from the repository root. Reuse its persistent browser profile and debugging endpoint instead of launching a temporary extension-disabled browser. Follow [the local-server workflow](../../docs/en/modules/userscript/development.md#iterate-in-tampermonkey-with-the-local-server). Ordinary automated tests must not launch this environment.

Start with `pnpm --filter @any-music/userscript test` and `pnpm --filter @any-music/userscript typecheck`. Build consumers after public style/export changes; complete root checks before committing.

- Tag metadata and its separate `/vue` loader come from the build directory. The creation workspace is paused.
- Built-in sources (`bilibili`, `netease`) load lazily via `@any-music/service-client` (`createBackendMusicSources`). Disablement/invalidation cancels listings/resolution/media; restoration never replays old tasks. Zero usable sources must not block core views.
- `features/plugins/built-in-theme-directory` owns metadata only; `built-in-themes` registers the Classic root as the production renderer and fallback. The sole `MusicSourceWorkbench` owns one controller/audio above the complete `ThemeHost`. Build audits record actual static execution graphs.
