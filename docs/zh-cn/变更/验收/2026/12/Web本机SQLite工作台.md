---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web 本机 SQLite 工作台

[English](../../../../../en/changes/acceptance/2026/12/web-local-sqlite.md)

2026-12-02 用户确定在本机浏览器运行 Web，使用本地 SQLite 持久化。启动命令通过 IPv4 回环地址提供已构建的歌单页和 Classic。歌单服务为本机安装对应的单一用户保存名称和可选简介。Classic 可播放资料库继续使用浏览器存储。[本机启动说明](../../../../板块/Web工作台.md#本机运行与-sqlite)。

## 本地自动化

Windows x64，基于 `e52fb1b` 的工作区，使用 Node.js 24.11.1、pnpm 10.23.0 和 Rust 1.91.1。

- `pnpm build:web`、`pnpm build:web-service` 均通过。Vite 仍提示 Classic 入口的 JavaScript 分块经最小化后为 2,501.52 kB。
- `pnpm --filter @any-music/web test` 通过 8 项，`pnpm --filter @any-music/web typecheck` 通过。共享资料库定向回归 `pnpm --filter @any-music/music-workbench test use-local-music-library` 通过 19 项。
- `cargo test -p am-web-service --locked` 通过 4 项集成测试，覆盖本机来源检查及同文件重启。`cargo clippy -p am-web-service --all-targets --locked -- -D warnings`、`pnpm check:native`、`pnpm check:rust:msrv` 和 `pnpm check:rust:deny` 通过。
- `pnpm check:web:deployment` 通过 1 项，使用带合成 Bearer 身份的回环 HTTPS 环境。`pnpm start:web:local` 启动发布版，已构建的页面返回 `200`。

## 本机 Chrome 实测

使用 Chrome 158.0.8127.37、一个隔离的浏览器配置文件和发布版页面。重启服务时复用同一测试 SQLite 文件。

- 歌单页面返回 `200`。首次读取返回 `200`，页面直接打开，无需登录。
- 提交 `P-LOCAL-SQLITE` 返回 `201`。页面显示该歌单，SQLite 只读查询也读到已提交的名称。
- 整页刷新后读取返回 `200`，`P-LOCAL-SQLITE` 恢复显示。Rust 服务使用同一文件重启后，在同一 Chrome 配置文件刷新，读取返回 `200`，歌单再次恢复。
- 点击 Classic 链接，`index.html` 返回 `200` 并挂载工作台。Classic 播放的独立验证见 [本地歌单编辑验收](WebClassic本地歌单编辑.md)。

## 后续部署

公网 HTTPS、身份提供方登录、真实账号隔离及部署后静态站点的停机表现列入 [后续 HTTPS 计划](../../../../计划/未来/WebHTTPS部署Chrome验收.md)。
