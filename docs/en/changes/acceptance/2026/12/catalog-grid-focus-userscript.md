---
documentType: change-acceptance
runtimeScope: userscript
status: passed
---

# Discover grid focus in installed Userscript

[中文](../../../../../zh-cn/变更/验收/2026/12/发现页网格焦点用户脚本.md)

On 2026-11-29 the user approved temporary acceptance of the Classic Discover focus fix in the Userscript production bundle. The [Windows Bilibili case passed](../11/catalog-grid-focus.md). For Userscript, the shared grid regression, production build inspection and bootstrap/theme tests passed.

- [x] On 2026-12-09, automated CDP verification on the installed Tampermonkey production bundle (`apps/userscript/dist/any-music.user.js`, v0.2.1, HEAD `4cba429`, with GM storage backed up before testing and fully restored afterwards) passed on a live host page (`https://example.com/`): searched Bilibili, entered the new Bilibili result list for the first time with immediate responsiveness and no freeze, opened and closed Track Actions (`歌曲操作`) via both the close button and `Escape` with focus restored to the track's actions trigger each time, and returned to the Discover directory (`返回音乐列表`) where all directory cards rendered normally, focus returned to the Bilibili list card, and filter controls responded immediately with zero console errors.

Accepted on 2026-12-09 after completing the installed Tampermonkey Userscript production check.
