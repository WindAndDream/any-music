---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web Classic local playlist editing

[中文](../../../../../zh-cn/变更/验收/2026/12/WebClassic本地歌单编辑.md)

Web and Tauri both compose the shared workbench and Classic views for playlist details, track moves and removal. Chrome reproduced a lost track order when the page reloaded during the library's one-second save throttle. The shared library now saves committed order changes immediately through the existing repository and skips writes for unchanged order. The Web build bundles a second synthetic WAV with a distinct stable identity to exercise ordering and playback. [Shared playlist contract](../../../../modules/library/playlists.md).

## Automated verification

Verified on 2026-12-02 with the working changes based on `e52fb1b`, Windows x64, Node.js 24.11.1 and pnpm 10.23.0.

- `pnpm --filter @any-music/web test` passed all 7 tests. `pnpm --filter @any-music/web typecheck` passed.
- `pnpm build:web` passed and emitted `index.html` and both WAV assets. Vite reported a chunk-size warning.
- `pnpm --filter @any-music/music-workbench test` passed all 610 tests, including the immediate repository write for a changed order. `pnpm --filter @any-music/music-workbench typecheck` passed.

## Local Chrome verification

Opened the production `index.html` through loopback HTTP in a fresh headless Chrome 158 profile. Classic actions were driven with Chrome mouse and keyboard input.

- Created a local playlist in **我的歌单**, added **同源测试曲目** followed by **同源测试曲目（高音）**, then renamed the playlist under **歌单信息**. The new name was visible after reloading.
- Used Arrow Up on the second track's cover. Reloaded immediately and confirmed the high-tone track stayed ahead of the original track. The persisted track IDs matched the visible order.
- Selected the original track through **操作器**, chose **移除已选** and confirmed. Reloaded immediately and found only the high-tone track in the renamed playlist.
- Played the retained track from the playlist. Chrome received a same-origin `206` WAV response, emitted `playing` and reached `ended` at 2.0 seconds. Peak sampled audio RMS was 0.108. The local snapshot contained stable track IDs and no resolved media URLs.
- Added the original track again and used a mouse long press on the high-tone cover to drag it past the original track. The active drag continued through the move, and an immediate reload kept the resulting order.

## Remaining differences

The requested rename, reorder, removal and replay flow has no remaining differences in local Web Classic. The desktop comparison used the shared code path. This record covers the built local `index.html` in Chrome. [Web workbench contract](../../../../modules/web.md).
