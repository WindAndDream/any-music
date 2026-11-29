---
documentType: change-acceptance
runtimeScope: userscript
status: temporary-accepted
---

# Discover grid focus in installed Userscript

[中文](../../../zh-cn/变更/临时验收/发现页网格焦点用户脚本.md)

On 2026-11-29 the user approved temporary acceptance of the Classic Discover focus fix in the Userscript production bundle. The [Windows Bilibili case passed](../acceptance/catalog-grid-focus.md). For Userscript, the shared grid regression, production build inspection and bootstrap/theme tests passed.

Next: use the installed Tampermonkey production bundle that includes the fix. Search Bilibili, enter results for the first time, open and close Track Actions, and return to the Discover directory. Verify that the controls respond, focus returns and the directory renders.
