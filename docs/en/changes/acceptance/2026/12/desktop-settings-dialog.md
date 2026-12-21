---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# Use centered AppDialog for desktop settings

[中文](../../../../../zh-cn/变更/验收/2026/12/桌面端设置弹窗.md)

Switch the PC global settings modal from sliding up via `BottomSheet` to the centered `AppDialog` presentation and fade-and-scale enter/leave transition used by Display Mode, while keeping mobile full-viewport `BottomSheet` behavior unchanged.

## Implemented changes

- **Added `settings` size to `AppDialog` (`packages/ui/src/components/AppDialog.vue`)**: added `'settings'` to `AppDialog`'s `size` prop and styled `.app-dialog__panel--settings` with the centered desktop settings dimensions (`inline-size: min(100%, 1040px)`, `block-size: min(82dvh, 800px)`, `max-block-size: 100%`) and zero-padding, `overflow: hidden` content container so `SettingsNavigation` retains independent column scrolling.
- **Switched desktop settings overlay in Classic (`packages/theme-default/src/ClassicRoot.vue`)**: rendered `AppDialog` when `settingsMobileLayout` is false and kept `BottomSheet` on mobile (`settingsMobileLayout` true), preserving focus return, `suspended` semantics and child dialog stacking order.
- **Tests and docs (`AppDialog.test.ts`, `ClassicRoot.test.ts`, `docs/en/modules/ui/settings.md`, `docs/zh-cn/板块/界面/设置.md`)**: added unit coverage for `AppDialog` `size="settings"` and desktop/mobile overlay selection in `ClassicRoot`, and updated both locale settings contracts.

## Verification status

- [x] Targeted package tests and full repository verification gates (`pnpm test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`, `pnpm check:privacy`).
- [ ] Live Tauri desktop and installed Userscript visual inspection of opening/closing global settings on PC (fade-and-scale enter/leave matching Display Mode, reduced motion, nested settings dialogs, and mobile BottomSheet fallback) — open pending explicit live runtime check.

Next: run live visual verification in Tauri desktop and installed Userscript when requested.
