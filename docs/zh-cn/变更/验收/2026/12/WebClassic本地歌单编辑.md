---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web Classic 本地歌单编辑

[English](../../../../../en/changes/acceptance/2026/12/web-classic-local-playlist-editing.md)

Web 与 Tauri 的歌单信息、曲目移动和移除共用工作台与 Classic 视图。Chrome 实测发现，在资料库的一秒保存延迟内刷新会丢失新顺序。共享资料库现在通过现有仓储立即保存已提交的顺序，顺序无变化时跳过写入。Web 随构建提供第二首有独立稳定身份的合成 WAV，用于验证两首曲目的排序与播放。[共享歌单契约](../../../../板块/资料库/歌单与导入导出.md)。

## 自动化验证

2026-12-02 在 Windows x64 验证基于 `e52fb1b` 的工作区，使用 Node.js 24.11.1 和 pnpm 10.23.0。

- `pnpm --filter @any-music/web test` 通过 7 项。`pnpm --filter @any-music/web typecheck` 通过。
- `pnpm build:web` 通过，生成 `index.html` 和两份 WAV。Vite 报告包体大小警告。
- `pnpm --filter @any-music/music-workbench test` 通过 610 项，包含顺序变更立即写入仓储的回归验证。`pnpm --filter @any-music/music-workbench typecheck` 通过。

## 本机 Chrome 实测

通过回环 HTTP 在全新资料的无头 Chrome 158 中打开发布产物 `index.html`，用 Chrome 鼠标和键盘输入操作 Classic。

- 在**我的歌单**创建本地歌单，按顺序加入**同源测试曲目**和**同源测试曲目（高音）**，在**歌单信息**中改名。刷新后仍显示新名称。
- 聚焦第二首的封面并按上方向键。立即刷新，高音曲目仍排在原曲目之前，保存的曲目 ID 顺序与界面一致。
- 在**操作器**中勾选原曲目，点击**移除已选**并确认。立即刷新，重命名后的歌单只保留高音曲目。
- 从歌单播放保留曲目。同源 WAV 请求返回 `206`，Chrome 触发 `playing`，播放到 2.0 秒触发 `ended`，采样音频 RMS 最大值为 0.108。本地快照保存了稳定曲目 ID，没有保存解析后的媒体 URL。
- 重新加入原曲目后，用鼠标长按高音曲目封面，再拖过原曲目。移动过程中拖动保持激活，松手后立即刷新仍保留拖动得到的顺序。

## 剩余差异

本机 Web Classic 的改名、排序、移除和刷新后播放流程未发现剩余差异。桌面流程已沿共享代码核对。本轮浏览器验收覆盖在 Chrome 打开的本地构建 `index.html`。[Web 工作台契约](../../../../板块/Web工作台.md)。
