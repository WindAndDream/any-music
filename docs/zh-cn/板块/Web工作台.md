---
documentType: module-contract
runtimeScope: repository
---

# Web 工作台

[English](../../en/modules/web.md)

`apps/web` 挂载共享内嵌工作台和 Classic 完整主题，随应用发布一首两秒的合成 WAV 曲目。在 Classic 打开**发现**，搜索**同源测试**，点击**查看歌曲**后播放。在**我的歌单**创建本地歌单，再从曲目的**操作**菜单加入歌单。

Web 适配器将工作台的稳定值写入当前源的 `localStorage`，使用 `any-music:web:` 命名空间。同源刷新会恢复已保存的歌单。配额不足时，Classic 显示 `storage-write-failed`（`AM-5002`）。工作台在当前页面保留修改以便重试，刷新会读取最近一次成功保存的数据。

测试来源按需将稳定身份解析为构建内的媒体 URL，共享音频元素优先尝试原生播放。HTTP 回退端口允许对该资源发起 GET，支持有界读取和取消，并拒绝重定向。Web 使用 `externalPlugins: none`。测试来源随构建发布，无需账号。

运行 `pnpm build:web`，把 `apps/web/dist` 及其 `assets` 目录部署在同一个 HTTP(S) 源下。产物使用相对 URL，支持子路径部署。验证结果见[变更记录](../变更/验收/Web首条工作台链路.md)。
