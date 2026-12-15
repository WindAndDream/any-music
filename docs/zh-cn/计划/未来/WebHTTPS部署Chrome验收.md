---
documentType: future-plan
runtimeScope: repository
status: proposed
---

# Web HTTPS 部署 Chrome 验收

[English](../../../en/plans/future/web-deployed-https-acceptance.md)

在获授权的 HTTPS 测试部署中使用 Chrome 验收私有歌单，以及 Rust 服务停机时的本地 Classic 播放。范围限于现有 Web 入口和歌单 API。

2026-12-02 用户确定本轮交付本机浏览器与 SQLite。启动公网部署工作后再执行此处检查，先确认部署的前端构建和服务产物，再从 `remote.html` 开始实测。[当前本机流程](../../板块/Web工作台.md#本机运行与-sqlite)。

## 此前的本地自动化

2026-12-02 在 Windows x64 上检查基于 `e52fb1b` 的工作区，包含已有的 Web 未提交改动。命令从仓库根目录运行，使用 Node.js 24.11.1、pnpm 10.23.0 和 Rust 1.91.1。

- `pnpm build:web` 通过，生成两个 HTML 入口和两份内置 WAV。Vite 提示 Classic 入口的 JavaScript 分块经最小化后为 2,501.52 kB。
- `pnpm build:web-service` 通过，生成 Windows 发布版 `am-web-service.exe`。
- `pnpm check:web:deployment` 通过 1 项，使用 OpenSSL 3.5.7。两个页面和入口资源在回环 HTTPS 子路径返回 `200`。合成账号 A、B 各自创建歌单（`201`）并读取自己的数据（`200`），复用同一临时 SQLite 文件重启后仍相互隔离。另行签发的已过期令牌返回 `401`，新令牌返回 `200`。停止测试进程后 API 返回 `502`，Classic 页面和原内置 WAV 返回 `200`。
- `pnpm --filter @any-music/web test` 通过 7 项，覆盖远程账号切换和 Classic 重新挂载时恢复歌单。
- `pnpm --filter @any-music/web typecheck` 通过。
- `cargo test -p am-web-service --locked` 通过 3 项集成测试。

## 部署环境 Chrome 实测

部署环境的 Chrome 场景和服务操作均待验收。以下条件仍需由测试部署负责人确认。

- 获授权的 HTTPS 源和静态前缀。该源需提供两个入口，并将 `<前缀>/api/v1/playlists` 转发到测试服务。
- 绑定到不同服务用户且具备读写权限的测试账号 A、B，以及面向配置受众获取短时效访问令牌、保留至过期并获取新令牌的方式。
- 测试服务标识、可代为操作的负责人或获授权的重启、停止和启动命令，以及批准的停机窗口。
- 重启前后复用同一持久化 `AM_WEB_DATABASE_FILE`，以及停机期间静态 HTTPS 站点持续可访问的确认。

## 剩余验收步骤

在同一 Chrome 配置文件中访问部署源，使用账号代号、测试歌单代号、HTTP 状态码和界面结果记录证据。

- [ ] 打开 `<前缀>/remote.html`，用 A、B 分别连接并创建可区分的歌单 `P-A`、`P-B`（预期 `201`）。断开后切换账号，再分别连接读取（预期 `200`）。确认各自可见自己的测试歌单，且对方的测试歌单未显示。
- [ ] 用有效短时效令牌连接（预期 `200`）。断开并等待该令牌过期，再用同一个令牌连接（预期 `401`，页面提示登录状态已失效）。换新令牌后读回该账号的歌单（预期 `200`）。
- [ ] 使用同一持久化 SQLite 文件重启测试 Rust 服务。A、B 分别重新连接，确认歌单仍可读取且相互隔离（各预期 `200`）。
- [ ] 停机前在 Classic 的**我的歌单**创建 `P-LOCAL`。进入**发现**，搜索**同源测试**并点击**查看歌曲**，从曲目的**操作**菜单加入歌单。在批准窗口停止服务，记录 API 不可用时的实际状态。在同一 Chrome 配置文件中打开同源 `<前缀>/index.html`，确认 `P-LOCAL` 恢复，整页刷新后从该歌单播放曲目直到结束。
- [ ] 停止服务后，即使 Classic 检查中断也要恢复服务。重新连接 A、B，确认读取返回 `200` 且各自只能读到自己的测试歌单。

回环冒烟检查使用合成身份、临时 SQLite 和 HTTP 断言。实际部署的 TLS 与反代、签发方令牌续期、页面失效提示、部署数据库持久性和停机期间播放仍待验收。此前本机 Chrome 结果见 [Web 宿主与私有歌单](../../变更/验收/2026/12/Web宿主与私有歌单.md) 和 [Web Classic 本地歌单编辑](../../变更/验收/2026/12/WebClassic本地歌单编辑.md)。配置见 [Web 部署契约](../../板块/Web工作台.md#后续-https-部署)。
