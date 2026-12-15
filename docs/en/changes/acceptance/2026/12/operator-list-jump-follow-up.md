---
documentType: change-acceptance
runtimeScope: shared
status: passed
---

# Operator toggle checks in Userscript and additional collections

[中文](../../../../../zh-cn/变更/验收/2026/12/操作器列表跳动补测.md)

On 2026-11-29 the user approved temporary acceptance of the shared Operator fix for installed Userscript and the remaining collection cases. The [original Windows Listen Later regression passed](../11/operator-list-jump.md). Classic regressions and Userscript builds passed, and Windows basic toggles passed in Downloads and My Playlists overview with the available data.

- [x] On 2026-12-09, automated CDP verification on the Windows Tauri release (`target/release/any-music-tauri.exe`, HEAD `4cba429`, with local data backed up and restored) passed for all remaining Tauri collection cases at both desktop (`1280×850`) and narrow (`510×820`) viewports: long downloads (80 items), long flat playlist (102 tracks), platform-grouped overview (24 platforms), and drilled-in platform group (40 Bilibili tracks). Across 12 rapid open/close toggles after scrolling (635–664 animation frames sampled per case), max scroll-offset delta and max sampled-card position delta were both `0.00px`, and closing via either the close button or `Escape` restored focus to the Operator trigger.
- [x] On 2026-12-09, automated CDP verification on the installed Tampermonkey Userscript production bundle (`apps/userscript/dist/any-music.user.js`, v0.2.1, HEAD `4cba429`, with GM storage backed up and restored) passed for all five Userscript collection cases at both desktop (`1280×850`) and narrow (`510×820`) viewports: long Listen Later (100 tracks), long downloads (80 items), long flat playlist (102 tracks), platform-grouped overview (24 platforms), and drilled-in platform group (40 Bilibili tracks). Across 12 rapid open/close toggles after scrolling (225–658 animation frames sampled per case), max scroll-offset delta and max sampled-card position delta were both `0.00px`, and closing via either the close button or `Escape` restored focus to the Operator trigger.

Accepted on 2026-12-09 across Windows Tauri release and installed Tampermonkey Userscript production builds.
