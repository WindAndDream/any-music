---
documentType: change-acceptance
runtimeScope: shared
status: passed
---

# Playback failure feedback and automatic skipping

[中文](../../../../../zh-cn/变更/验收/2026/12/播放失败提示与自动跳过.md)

On 2026-11-29 the user approved temporary acceptance of this implemented Classic behavior in Userscript and Tauri. The shared queue, controller and storage tests passed again in the audit. On 2026-12-09 both the Windows Tauri release and installed Tampermonkey Userscript production checks passed.

Classic routes terminal playback failures to the top notice. The inline player and minimal-card status rows and the AM-2002 message in the track actions dialog were removed. **无法播放时自动跳过** is on by default, and an explicit off choice is saved. With the setting on, a chain of failures attempts each candidate at most once.

- [x] Implement the shared queue behavior and Classic settings and feedback.
- [x] Before changing the default, pass the Userscript and Tauri production frontend builds, shared package Vitest suites and type checks, both application `test/platform` suites, and root lint.
- [x] After changing the default, pass the targeted music-workbench queue, controller and product storage Vitest suites (87 tests) and `pnpm --filter @any-music/music-workbench typecheck`. The cases cover the default-on setting, restoring an explicit off choice and stopping an all-failed queue.
- [x] On 2026-12-09, automated CDP verification on the Windows Tauri release (`target/release/any-music-tauri.exe`, HEAD `4cba429`, with local data backed up and restored) passed: confirmed **无法播放时自动跳过** defaults to on, turning it off persists across a full app restart, playing an unplayable synthetic track shows the top notice (`.app-toast`) with no inline player/minimal-card status or `AM-2002` in track actions and does not auto-skip while off; after re-enabling (also verified persisted across restart), an all-failing 3-track queue attempts each track once and stops.
- [x] On 2026-12-09, automated CDP verification on the installed Tampermonkey Userscript production bundle (`apps/userscript/dist/any-music.user.js`, v0.2.1, HEAD `4cba429`, with GM storage backed up and restored) passed: confirmed **无法播放时自动跳过** defaults to on (`自动跳过已开启`), turning it off persists across a full host-page reload and reopen (`自动跳过已关闭`), playing an unplayable synthetic track while off shows the top notice (`.app-toast`) with no inline player or minimal-card status rows and no `AM-2002` in track actions and does not auto-skip; after re-enabling and reloading to confirm persistence, an all-failing 3-track queue attempts each track once and stops cleanly.

Accepted on 2026-12-09 across Windows Tauri release and installed Tampermonkey Userscript production builds.
