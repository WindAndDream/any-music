---
documentType: change-acceptance
runtimeScope: shared
status: passed
---

# Refine the song actions dialog

[中文](../../../../../zh-cn/变更/验收/2026/12/歌曲操作弹窗.md)

On 2026-11-29 the user approved temporary acceptance of the Classic Discover and Downloads dialogs integrated on `develop` by [PR #39](https://github.com/WindAndDream/any-music/pull/39). The focused Discover and Downloads component suites passed again, and the [candidate CI](https://github.com/WindAndDream/any-music/actions/runs/46140700751) passed. On 2026-12-09 both the Windows Tauri release and installed Tampermonkey Userscript production checks passed.

Each name in the title area occupies one line and ends with an ellipsis when it overflows.

- [x] `pnpm --filter @any-music/theme-default test CatalogTrackActionsDialog DownloadTrackActionsDialog` passed 20 tests, including the full-name preview.
- [x] `pnpm --filter @any-music/theme-default typecheck` and `node scripts/check-package-boundaries.mjs` passed.
- [x] `pnpm build:userscript` and `pnpm --filter @any-music/tauri build:frontend` passed.
- [x] On 2026-12-09, automated CDP verification on the Windows Tauri release (`target/release/any-music-tauri.exe`, HEAD `4cba429`, with local data backed up and restored) passed in a narrow viewport (`412×820`) for both Discover and Downloads dialogs using long synthetic custom and original names: two-row summary layout (song name above artwork-left / metadata-right), custom name above `原名`, single-line ellipsis on both, no `AM-2002` shown in Downloads; opening `完整歌名` (bold heading, regular body) via touch and keyboard (`Enter` / `Escape`) returned focus to the title trigger after closing; hovering the trigger scaled (`1.15x`) and highlighted only the eye icon with transitions under `prefers-reduced-motion: no-preference`, and disabled transform/transition while keeping icon color feedback under `prefers-reduced-motion: reduce`.
- [x] On 2026-12-09, automated CDP verification on the installed Tampermonkey Userscript production bundle (`apps/userscript/dist/any-music.user.js`, v0.2.1, HEAD `4cba429`, with GM storage backed up and restored) passed in a narrow viewport (`412×820`) for both Discover and Downloads dialogs with long synthetic custom names: confirmed the two-row summary layout (song name above artwork-left / metadata-right), custom name on top with `原名` directly beneath, single-line ellipsis (`white-space: nowrap; text-overflow: ellipsis`, overflowing on long names), and no `AM-2002` in Downloads; opening `完整歌名` (heading weight `700`, body weight `400`) via both mobile touch (`412×820`, touch emulation) and keyboard (`Enter` / `Escape`) returned focus to the title trigger after closing; hovering the title trigger scaled (`matrix(1.15, 0, 0, 1.15, 0, 0)`) and highlighted only the eye icon with transitions under `prefers-reduced-motion: no-preference`, and disabled transform/transition (`none`) while keeping color highlight under `prefers-reduced-motion: reduce`.

Accepted on 2026-12-09 across Windows Tauri release and installed Tampermonkey Userscript production builds.

## Summary layout and verification

In Classic Discover and Downloads, put the song name above a row with artwork on the left and song information on the right. Show the custom name first when present, with the original directly beneath it. Hover animates only the eye icon.

- [x] `pnpm --filter @any-music/theme-default test` passed 578 tests, including original and custom names and the full-name preview.
- [x] `pnpm --filter @any-music/ui test` passed 1,106 tests. `pnpm --filter @any-music/theme-default --filter @any-music/ui typecheck` and `node scripts/check-package-boundaries.mjs` passed.
- [x] `pnpm build:userscript` and `pnpm --filter @any-music/tauri build:frontend` passed.
- [x] `pnpm lint`, the scoped `oxfmt --check` and `git diff --check` passed.

## Earlier verification

Classic Downloads removed the separate status section. Both dialogs offer a full-name preview with a bold heading and regular-weight song text.

- [x] `pnpm --filter @any-music/theme-default test` passed 578 tests after fixing the missing page-local entries. The 40 focused dialog tests passed again after the spacing and hover changes.
- [x] `pnpm --filter @any-music/theme-default typecheck` and `node scripts/check-package-boundaries.mjs` passed.
- [x] `pnpm build:userscript` and `pnpm --filter @any-music/tauri build:frontend` passed.
- [x] After the font-weight adjustment, both frontend builds and all 20 focused preview and download dialog tests passed.
