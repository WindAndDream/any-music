---
documentType: change-steps
runtimeScope: tauri
status: passed
---

# 恢复 Android 发布编译

[English](../../../../../en/changes/acceptance/2026/11/android-release-compilation.md)

解除发布 PR #34 的阻塞，并在下次发版前发现 Android 引用桌面专用 API 的问题。[失败的候选构建](https://github.com/WindAndDream/any-music/actions/runs/46036941839)中，Android arm64 和 x64 都因内嵌账号 WebView 的生命周期及布局操作报出 `E0599`。

- [x] 子 WebView 的关闭、布局和焦点操作仅在桌面端编译，Windows 及测试保留目录页面归属校验。
- [x] 将现有 Android arm64 原生检查纳入仓库必需 CI，两个 Android ABI 继续进入发布打包矩阵。
- [x] 本地复现 `E0599` 后通过 `pnpm check:mobile:android` 验证修复。`pnpm check:mobile:boundaries` 和 `actionlint` 也已通过。
- [x] 在 Windows x64 上使用 NDK 30.0.16248370 和 OpenJDK 25.0.3，执行 `pnpm build:mobile:android x86_64 --release` 和 `pnpm build:mobile:android aarch64 --release`，生成未签名的 APK 和 AAB。`pnpm test`、`pnpm check:native`、`pnpm check:rust:msrv` 和 `pnpm check:rust:deny` 均通过。
- [x] [PR #35 的必需 Android CI](https://github.com/WindAndDream/any-music/actions/runs/46042220899/job/140652552981)通过。[PR #34 更新候选 `da845c9`](https://github.com/WindAndDream/any-music/actions/runs/46043745075)的 arm64 原生 CI 和 arm64、x64 打包任务均通过。[v0.2.0 正式发布](https://github.com/WindAndDream/any-music/releases/tag/v0.2.0)包含两种 ABI 的签名 APK 和 AAB。

2026-11-29 确认编译和打包范围通过验收。签名产物的设备实测与分发渠道检查继续由 [Android 发布验收](../../Android发布.md)记录。
