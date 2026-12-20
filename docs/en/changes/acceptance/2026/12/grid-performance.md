---
documentType: change-acceptance
runtimeScope: shared
status: passed
---

# Grid and sidebar performance

[中文](../../../../../zh-cn/变更/验收/2026/12/网格与侧栏性能.md)

On 2026-12-14, live profiling, targeted fixes and matched BEFORE/AFTER remeasurement completed across installed Tampermonkey Userscript (`server:Any Music`, Chrome 158, Shadow DOM, real GM storage) and an isolated Windows Tauri dev session (`com.anymusic.gridperf`, WebView2 Edge, native IPC), with GM storage and local data backed up and restored.

## Implemented changes

- **Sparse O(K log K) row geometry and direct O(log K) visible-row resolution**: extended `createVirtualRowGeometry` with a bounded-deviation sparse representation (`defaultRowSize` + `rowSizes`) and O(K) `isSameVirtualRowGeometry`, updated `useMeasuredVirtualGrid` and `useMeasuredVirtualList` to resolve visible rows directly without O(N) virtualizer rebuilds on real height changes, and made grid `rowMembership` lazy and memoized per logical row.
- **Zero forced layout on natural measurement & column breakpoint crossing**: updated `useVirtualItemMeasurements` to commit native `ResizeObserverEntry.prototype.borderBoxSize` heights directly in a single microtask batch (eliminating forced `getBoundingClientRect()` reads during scrolling), added sub-pixel DPR tolerance (`0.05px`) to prevent fractional-DPR mismatch loops, and synchronized `useVirtualGridCssLayout` refresh via `onBeforeWidthChange` so crossing a column breakpoint avoids stale-column measurement followed by cache wipe and redundant post-render `getComputedStyle()` reads.
- **Reduced forced `scrollTop` reads in `useVirtualScrollAnchor`**: reused `metrics.scrollOffset` during scrolling and evaluated whether the anchored item actually shifted before reading `root.scrollTop`, keeping post-flush cancellation order intact for hide/root replacement.

## Verification and BEFORE / AFTER comparison

- [x] **Automated tests**: `pnpm --filter @any-music/ui test` (including new unit regressions for sparse/dense geometry equivalence, native `borderBoxSize` direct commits, DPR tolerance, `onBeforeWidthChange` breakpoint synchronization, and scroll-anchor non-forced reads) and `pnpm --filter @any-music/theme-default test` passed.
- [x] **Installed GM (`server:Any Music`, Chrome 158, `1442×1001`, DPR `1.75`, ~170 Hz rAF `p50=5.9 ms`, 3 ↔ 4 columns on sidebar toggle)**:
  - 80 items sidebar reversal (12 toggles, 700 ms): max frame interval `76.4 ms → 47.1 ms` (-38%), frames `> 33.4 ms` `13 → 6` (-54%), max long task `74 ms → 50 ms`.
  - 1,000 items sidebar reversal (12 toggles, 700 ms): max frame interval `105.8 ms → 58.9 ms` (-44%), max long task `111 ms → 60 ms` (-46%).
  - 1,000 items ordinary scroll (1,200 px/s): `p50=5.9 ms, p95=6.0 ms, p99=11.8 ms, max=11.9 ms`, `0` frames `> 16.7 ms`, `0` long tasks.
  - 1,000 items fast full-range sweep (5 s): `p99` `29.4 ms → 23.7 ms`, `max` `41.1 ms → 35.3 ms`, `0` long tasks.
  - Column-crossing anchor check (`scrollTop=20000`, `3 → 4 → 3` columns): logical row stayed anchored (`perf:291 → perf:288 → perf:288`).
- [x] **Isolated Windows Tauri dev (`com.anymusic.gridperf`, WebView2 Edge, `1280×851`, DPR `1.75`, ~170 Hz rAF `p50=5.9 ms`)**:
  - 80 items sidebar reversal (12 toggles, 600 ms): frames `> 16.7 ms` `2 → 1`, `TaskDuration` `1.288 s → 1.191 s`, `use-virtual-grid-css-layout` forced layout `27.6 ms → 0 ms`, `0` long tasks.
  - 1,000 items ordinary scroll (1,200 px/s): `p50=5.9 ms, p95=6.0 ms, p99=11.7 ms, max=17.6 ms`, frames `> 16.7 ms` `2 → 1`, `0` long tasks.
  - 1,000 items fast full-range sweep (5 s, varying heights): `p95` `23.5 ms → 17.7 ms`, `p99` `29.4 ms → 23.5 ms`, frames `> 16.7 ms` `105 → 72` (-31%), `use-virtual-item-measurements` forced layout `1,170.4 ms → 0 ms`, `0` long tasks.
  - 10,000 items ordinary scroll (1,200 px/s): `p50=5.9 ms, p95=6.0 ms, p99=11.8 ms, max=17.7 ms`, `1` frame `> 16.7 ms`, `0` long tasks.
  - 10,000 items fast full-range stress sweep (5 s, ~108,000 px/s, remounting all visible cards every frame): `p50` `41.2 ms → 35.3 ms`, `p95` `70.6 ms → 47.1 ms` (-33%), `max` `100.1 ms → 88.2 ms`, long tasks `34 (max 103 ms) → 3 (max 84 ms)` (-91%), `use-virtual-item-measurements` forced layout `1,753.6 ms → 0 ms`.
  - 10,000 items sidebar reversal (8 toggles, 650 ms): `max` `23.5 ms → 17.7 ms`, `use-virtual-grid-css-layout` forced layout `19.4 ms → 0 ms`, `0` long tasks.

## Remaining separate scopes

- Residual cost in the 10,000-item stress sweep (`~108,000 px/s`) comes from Blink laying out newly mounted card subtrees each frame plus legitimate scroll-anchor compensation when newly mounted overscan rows above the viewport exceed the static estimate. Residual ~47–59 ms peaks on GM 3 ↔ 4 column crossings come from Shadow DOM CSS Grid relayout and keyed FLIP animation setup.
- Staging/production activation of individual library virtual-list consumers remains governed by [library virtual-list acceptance](../11/virtual-library-lists.md).
- Overall storage write responsiveness remains tracked separately under [non-blocking library persistence](../../../../plans/future/nonblocking-library-persistence.md).

Accepted on 2026-12-14 across installed GM development runtime and isolated Windows Tauri development runtime; earlier reference baselines remain in [2026-11-06 GM](../../../../../baselines/virtual-lists/2026-11-06-c00-revalidation/userscript-review.json), [2026-11-06 native](../../../../../baselines/virtual-lists/2026-11-06-c00-revalidation/native-review.json), [2026-11-06 window ingress](../../../../../baselines/virtual-lists/2026-11-06-c00-window-ingress/native-review.json) and [2026-11-07 O01](../../../../../baselines/virtual-lists/2026-11-07-o01-row-equivalence/verification.json).
