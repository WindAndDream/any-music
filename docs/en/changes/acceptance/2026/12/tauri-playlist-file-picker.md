---
documentType: change-acceptance
runtimeScope: tauri
status: awaiting-acceptance
---

# Tauri desktop playlist cover upload and JSON import picker

[中文](../../../../../zh-cn/变更/验收/2026/12/Tauri桌面端歌单文件选择.md)

Fix silent no-op clicks on Upload Cover (in playlist creation/editing) and Import Playlist (in My Playlists) on Tauri Windows desktop by routing desktop file selection through Tauri's native file dialog while keeping `<input type="file">` for browser, userscript and mobile runtimes.

## Implemented changes

- **Native desktop file picker (`apps/tauri/src-tauri/src/system/file_picker.rs`, `src/system.rs`, `src/ipc.rs`, `permissions/product.toml`)**: added main-WebView-only `pick_local_file` supporting fixed `playlist-cover` and `playlist-json` kinds, reusing the native picker admission lock, enforcing the 5 MB read cap in Rust and returning basename, inferred MIME type and base64 bytes without exposing disk paths.
- **Tauri, workbench and Classic wiring (`apps/tauri/src/platform/pick-local-file.ts`, `configure-tauri-workbench.ts`, `packages/music-workbench`, `packages/ui`, `packages/theme-default`)**: injected `pickLocalFile` on Tauri desktop into `playlists.actions.pickCoverFile` and `pickImportFile`; updated `PlaylistCoverField.vue`, `PlaylistEditorDialog.vue`, `ClassicPlaylistOverview.vue` and `PlaylistCoverCropDialog.vue` focus return to use the native picker button/action when provided while preserving `<input type="file">` elsewhere; hid the redundant WebView `<input type="file">` ("选择其他文件") in `PluginPackagePreview.vue` whenever `nativePickerSupported` is true so Tauri uses its native `.amplugin` file dialog exclusively.

## Verification status

- [x] Focused Rust, Tauri, workbench and Classic unit tests plus full repository automated gates (`pnpm test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`, `pnpm check:native`, `pnpm check:rust:msrv`, `pnpm check:rust:deny`, `pnpm check:privacy`).
- [ ] Live Tauri Windows desktop check clicking Upload Cover in Create/Edit Playlist (confirming native picker opens, image enters crop dialog and focus returns), Import Playlist (confirming native picker opens and JSON imports) and plugin package import (confirming only the native picker entry is shown and opens the system dialog) — open pending live desktop check.

Next: verify Upload Cover and Import Playlist interactively in the built Tauri Windows desktop app.
