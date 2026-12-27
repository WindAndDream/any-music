---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# Auto-dismiss backend sync error top toast

[中文](../../../../zh-cn/变更/验收/2026/12/同步错误顶部提示自动收回.md)

## Goal and delivered scope

Fix the top error toast staying pinned indefinitely when a connected backend session emits a sync error (such as `曲目来源标识无效。（错误码：AM-1001）` during music search/playback tests).

- **Shared backend client (`packages/service-client/src/platform/use-backend-sync-error-toast.ts`, `packages/service-client/src/vue.ts`)**:
  - Added `useBackendSyncErrorToast`, built on `@any-music/ui`'s `useToastNotice({ durationMs: 5000 })`, watching connected backend `syncErrorMessage` and `syncErrorState`.
  - Auto-dismisses the floating top toast after 5 seconds while preserving `session.syncErrorState` for the inline settings panel (`BackendConnectionPanel`), supports hover/focus pause via `setPaused`, prevents repeated errors during active display/cooldown from extending the toast indefinitely, re-notifies on a fresh error object after cooldown, and dismisses immediately on sync recovery, disconnect, or startup alert takeover.
- **Application shells (`apps/web/src/App.vue`, `apps/userscript/src/App.vue`, `apps/tauri/src/App.vue`)**:
  - Replaced direct `:message` bindings on the sync-error `<AppToast>` with `useBackendSyncErrorToast(...)` and `@pause-change`.
  - Scoped sibling `removeNotice` / `infoToast` visibility guards to the active toast message so lower-priority notices are no longer blocked after the sync error toast retracts.

## Automated verification evidence

- `packages/service-client`: `use-backend-sync-error-toast.test.ts`, `BackendStartupAlertToast.test.ts`, `service-client.test.ts` (3 files, 16 passed) + `vue-tsc` passed.
- `apps/web`: `web-workbench.test.ts` (1 file, 4 passed, including `AM-1001` top toast auto-dismiss and hover pause in jsdom) + `vue-tsc` + `pnpm build:web` passed.
- `apps/userscript`: 9 files, 34 passed (including `AM-1001` top toast auto-dismiss and hover pause) + `typecheck` + `pnpm build:userscript` passed.
- `apps/tauri`: `App.startup-alert.test.ts` & `App.account-overlays.test.ts` (2 files, 4 passed, including `AM-1001` top toast auto-dismiss and hover pause) + `vue-tsc` + `build:frontend` passed.
- Root checks: `pnpm lint` (including package boundaries, plugin isolation, VM and mobile boundaries) and `pnpm format:check` passed.

## Remaining live acceptance

- Live UI check in Web, Userscript, or Tauri when triggering a backend sync error (e.g. `AM-1001`): verify the top error toast animates out after 5 seconds, pauses while hovered/focused, and leaves subsequent notices unobstructed.

Next: run live UI check when requested by the user.
