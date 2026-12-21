---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# Smooth sidebar content surface transitions

[中文](../../../../../zh-cn/变更/验收/2026/12/侧栏内容灰底过渡优化.md)

Eliminate the single-frame edge flash of the gray content surface (`--am-color-surface-subtle`) when expanding or collapsing the desktop sidebar (left or right side) across Classic sections (Favorites, Listen Later, Playlists, History, Downloads, Tags, Plugins, and Discover), while preserving single-layout performance and high frame rate.

## Implemented changes

- **Far-edge anchored bidirectional shell & reversal sync (`MusicAppShell.vue`, `use-sidebar-grid-motion.ts`)**: anchored `.music-app-shell__content` to the far edge (`justify-self: end` for left rail, `start` for right rail) during both expand and collapse without dynamically toggling `will-change: transform`, preventing far-side gutter/scrollbar jumps and per-frame main-thread scroll-container shifting on collapse; published side-dependent surface/control motion tokens on `.music-app-shell__content` (keeping theme CSS side-agnostic) plus proportional `--am-shell-rail-travel` / `--am-shell-rail-duration` on mid-flight reversals consumed by both CSS surface motion and `useSidebarGridMotion`.
- **Unclipped GPU-composited surface, toolbar, and header motion (`packages/theme-default/src/styles/index.scss`)**: temporarily unclipped inner `overflow-x: clip` page wrappers during desktop sidebar transitions (fixing clipped `box-shadow` and clipped FLIP cards); replaced the static `box-shadow` workaround with GPU-composited solid-color `::before` strips (`scaleX(1) -> scaleX(0)` anchored at the surface edge on expand) and `::after` outer-background gutter masks (sliding beside the retracting rail on collapse) across normal collections, detail views (`.listen-queue__view--detail .listen-queue__results`), Downloads, Tags, Plugins, and Discover (lists and tracks), synchronized with rail-adjacent toolbar/sticky-header controls; preserved `--am-catalog-page-padding` when applying Discover's expand rail-delta inset.

## Verification status

- [x] Automated checks (`pnpm --filter @any-music/ui test`, `pnpm --filter @any-music/theme-default test`, `pnpm typecheck`, `pnpm lint`, `pnpm format:check`, `pnpm build`) passed.
- [ ] Live Tauri desktop and installed Userscript visual/frame-time inspection (Favorites, Listen Later, Playlists overview & detail, History, Downloads, Tags, Plugins, Discover lists & tracks; left/right rail, expand/collapse, scrolled sticky toolbars, mid-flight reversals, light/dark themes, reduced motion) — open pending explicit live runtime check.

Next: run live visual and frame-time verification in Tauri desktop and installed Userscript when requested.
