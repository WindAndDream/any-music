---
documentType: change-steps
runtimeScope: repository
status: awaiting-acceptance
---

# Web 宿主与私有歌单

[English](../../../en/changes/acceptance/web-host-playlists.md)

`apps/web` 是 Web 平台入口。`crates/am-web-service` 中独立运行的 Rust 服务持有可信操作身份、私有歌单操作、HTTP 与 SQLite，通过根 Cargo workspace 构建，延续 [Web 模块](../../板块/Web工作台.md#私有远程歌单)记录的 v1 路由、存储结构和认证配置。原 Node 服务包和服务专用 TypeScript 导出已移除。参见 [A01 数据归属清单](../../板块/Web宿主数据归属.md)。

## 验证

- 2026-12-02 在 Windows x64 验证基于 `2179e3f` 的工作区。JS 检查使用 Node.js 24.22.1 和 pnpm 10.23.0，发布工具链为 Rust 1.91.1。
- `cargo test -p am-web-service --locked` 通过 3 项回环 HTTP 测试，覆盖令牌校验、用户归属、写入权限、拒绝客户端指定归属、请求大小、并发重名和重启恢复。服务启动前建立的 v1 SQLite 测试库可直接打开，外部结构的数据库被拒绝且原数据保留。
- `pnpm --filter @any-music/web test` 通过 7 项，Web 类型检查通过。以合成绑定从测试目录直接运行 Windows 发布可执行文件，成功执行认证后的创建和读取。Web 构建产物包含远程页面的相对路径样式表。
- `pnpm check:rust:msrv` 在 Rust 1.90 通过。仅审计 Web crate 的依赖时，公告、禁用项、许可和来源检查均通过。
- `pnpm test`、`pnpm build`（含类型检查和 Clippy）、`pnpm check:native`、`pnpm lint`、`pnpm format:check`、`pnpm privacy:setup`、`pnpm check:privacy` 和 `pnpm check:privacy:history` 均通过。文档相对链接和 `git diff HEAD --check` 都已验证。
- [独立的 Dalek 升级](插件包依赖审计.md)恢复了 `pnpm check:rust:deny`。纳入 Web 服务后，工作区解析到 `curve25519-dalek` 5.1.0，四项审计均通过。
- 2026-12-02 拆分服务分支后，在 Windows x64 上通过 `cargo test -p am-web-service --locked`（3 项）、`pnpm --filter @any-music/web test`（7 项）、Web 类型检查、`pnpm build:web`、`pnpm build:web-service` 和 `pnpm check:rust:msrv`。两个 HTML 入口均引用相对路径产物，更新锁文件后仍可构建服务可执行文件。

## 待验收的 HTTPS 链路

按 [Web 部署配置](../../板块/Web工作台.md#部署)部署静态产物和 Rust 可执行文件。使用真实身份提供者和两个测试账号，分别映射到不同的服务本地用户。使用测试歌单名，记录验证结果时省略令牌及账号内容。

- [ ] 打开 `remote.html`，两个账号各创建并读取一张不同的歌单。切换账号重新连接，确认每个账号只看到自己的歌单。
- [ ] 等待已签发令牌过期，确认 API 返回 `401`。用新令牌重新连接后确认该账号的歌单恢复显示。
- [ ] 用同一 SQLite 数据文件重启 Rust 服务。两个账号分别重新连接，确认各自的歌单仍可读取。
- [ ] 停止服务，在同一 HTTPS 源打开 `index.html`，播放内置曲目并确认本地歌单在刷新后仍可使用。

## 提交与 PR 边界

各 PR 目标均为 `develop`。依次合入 [Rust 审计修复](https://github.com/WindAndDream/any-music/pull/41)、Checkout 规范、独立 Web 入口和服务后续改动。本地主题分支按这个顺序建立。每次合并前等待独立审阅和当前提交的 CI。

| 主题分支                           | 范围                                                    |
| ---------------------------------- | ------------------------------------------------------- |
| `fix/existing-checkout-policy`     | 根指南及双语 Git Flow 规范                              |
| `feature/web-first-workbench-flow` | 独立 Classic 应用、运行端标识、主题构建及测试           |
| `feature/web-private-playlists`    | A01 归属清单、Rust 服务及测试、`remote.html` 和部署文档 |
