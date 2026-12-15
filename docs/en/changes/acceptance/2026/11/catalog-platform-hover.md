---
documentType: change-acceptance
runtimeScope: shared
status: passed
---

# Align the mobile catalog platform highlight

[中文](../../../../../zh-cn/变更/验收/2026/11/移动端目录平台悬停.md)

The Classic Discover track-page highlight follows the visible platform label. Screenshot feedback led to 4px of padding above and below the text and 8px on each side. The platform text keeps its alignment and the details button retains its 44px minimum height.

- [x] `pnpm --filter @any-music/theme-default test` passed all 573 tests, including the padded hover style regression.
- [x] `pnpm --filter @any-music/theme-default typecheck` and `node scripts/check-package-boundaries.mjs` passed.
- [x] `pnpm build:userscript` and `pnpm --filter @any-music/tauri build:frontend` passed.

Accepted on 2026-11-29 for the visual adjustment. The audit reran `ProductWorkbench.layout.test.ts` successfully. Its narrow-layout regression covers the label-sized highlight, long-label ellipsis and 44px target. The layout regression and recorded builds satisfy this adjustment.
