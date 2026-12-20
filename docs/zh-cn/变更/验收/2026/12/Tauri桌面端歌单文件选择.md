---
documentType: change-acceptance
runtimeScope: tauri
status: awaiting-acceptance
---

# Tauri 桌面端歌单封面上传与导入文件选择

[English](../../../../../en/changes/acceptance/2026/12/tauri-playlist-file-picker.md)

修复在 Tauri Windows 桌面端中，点击创建／编辑歌单的“上传封面”和我的歌单中的“导入歌单”未弹出系统文件选择框的问题：桌面端改由 Tauri 原生文件对话框读取受限文件，浏览器、油猴脚本与移动端保留现有 `<input type="file">` 路径。

## 已实现改动

- **桌面端原生文件选择命令（`apps/tauri/src-tauri/src/system/file_picker.rs`、`src/system.rs`、`src/ipc.rs`、`permissions/product.toml`）**：新增仅主 WebView 可调用的 `pick_local_file` 命令，仅允许固定类型 `playlist-cover` 与 `playlist-json`，复用原生选择框并发锁并在 Rust 侧执行 5 MB 字节上限校验，只向渲染层返回文件名、推断的 MIME 类型与 base64 内容，不暴露磁盘路径。
- **Tauri、工作台与经典主题接入（`apps/tauri/src/platform/pick-local-file.ts`、`configure-tauri-workbench.ts`、`packages/music-workbench`、`packages/ui`、`packages/theme-default`）**：仅在桌面端注入 `pickLocalFile` 并映射为 `playlists.actions.pickCoverFile` 与 `pickImportFile`；更新 `PlaylistCoverField.vue`、`PlaylistEditorDialog.vue`、`ClassicPlaylistOverview.vue` 与 `PlaylistCoverCropDialog.vue` 焦点返回选择器，桌面端通过原生选择框触发，其他运行端继续使用 `<input type="file">`；并在 `PluginPackagePreview.vue` 中当 `nativePickerSupported` 为真时不再渲染冗余的 WebView `<input type="file">`（“选择其他文件”），统一使用原生 `.amplugin` 选择框。

## 验收状态

- [x] Rust、Tauri、工作台与默认主题针对性单元测试及全仓自动化门禁（`pnpm test`、`pnpm typecheck`、`pnpm lint`、`pnpm format:check`、`pnpm build`、`pnpm check:native`、`pnpm check:rust:msrv`、`pnpm check:rust:deny`、`pnpm check:privacy`）。
- [ ] Tauri Windows 桌面端实机交互验收：验证创建／编辑歌单点击“上传封面”弹出系统选择框并进入裁剪弹窗且关闭后焦点恢复、点击“导入歌单”弹出系统选择框并成功导入 JSON，以及插件包导入仅保留有效的“从系统选择插件包”入口 —— 待实机确认。

下一步：在构建后的 Tauri Windows 桌面端实机验证上传封面与导入歌单流程。
