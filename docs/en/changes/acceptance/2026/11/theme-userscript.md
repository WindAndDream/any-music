---
documentType: change-acceptance
runtimeScope: userscript
status: awaiting-acceptance
---

# Userscript theme acceptance

[中文](../../../../../zh-cn/变更/验收/2026/11/用户脚本主题.md)

**Awaiting acceptance.** Classic uses the [complete theme contract](../../../../modules/ui/themes.md). Check the current production bundle in the dedicated Tampermonkey environment when live inspection is requested.

- Earlier installed GM checks cover startup, playback, switch, hide/reload, download/cache fallback, Bilibili private, Douyin and NetEase cases, plus host-page overlays, appearance, focus, keyboard/pointer, scroll and protected surfaces. [R1](../../../../../baselines/theme-ui-migration/T13-gm-r1.json), [R2](../../../../../baselines/theme-ui-migration/T13-gm-r2.json), [R3](../../../../../baselines/theme-ui-migration/T13-gm-r3.json), [R4](../../../../../baselines/theme-ui-migration/T13-gm-r4.json).
- The [PC follow-up](../../../../../baselines/theme-ui-migration/T13-pc-2026-11-01.json) covers DOM/layout on its earlier installed production bundle. [Surface inventory](../../../../../baselines/theme-ui-migration/T00-surfaces.json) and [baseline artifact](../../../../../baselines/theme-ui-migration/T00.json) support comparison.
- Recheck Classic appearance settings, startup with a retired theme preference, cold start, real keyboard/pointer, scrolling and protected surfaces. Physical input, other browser/manager combinations and out-of-scope account/entitlement combinations are still open. Record exact artifact, browser, manager and input for each claimed result.
