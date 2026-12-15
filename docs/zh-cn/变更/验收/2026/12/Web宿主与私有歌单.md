---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web 宿主与私有歌单

[English](../../../../../en/changes/acceptance/2026/12/web-host-playlists.md)

`apps/web` 是 Web 平台入口。`crates/am-web-service` 中独立运行的 Rust 服务持有可信操作身份、私有歌单操作、HTTP 与 SQLite，通过根 Cargo workspace 构建，延续 [Web 模块](../../../../板块/Web工作台.md#私有远程歌单)记录的 v1 路由、存储结构和认证配置。原 Node 服务包和服务专用 TypeScript 导出已移除。参见 [A01 数据归属清单](../../../../板块/Web宿主数据归属.md)。

## 自动化验证

- 2026-12-02 在 Windows x64 验证基于 `2179e3f` 的工作区。JS 检查使用 Node.js 24.22.1 和 pnpm 10.23.0，发布工具链为 Rust 1.91.1。
- `cargo test -p am-web-service --locked` 通过 3 项回环 HTTP 测试，覆盖令牌校验、用户归属、写入权限、拒绝客户端指定归属、请求大小、并发重名和重启恢复。服务启动前建立的 v1 SQLite 测试库可直接打开，外部结构的数据库被拒绝且原数据保留。
- `pnpm --filter @any-music/web test` 通过 7 项，Web 类型检查通过。以合成绑定从测试目录直接运行 Windows 发布可执行文件，成功执行认证后的创建和读取。Web 构建产物包含远程页面的相对路径样式表。
- `pnpm check:rust:msrv` 在 Rust 1.90 通过。仅审计 Web crate 的依赖时，公告、禁用项、许可和来源检查均通过。
- `pnpm test`、`pnpm build`（含类型检查和 Clippy）、`pnpm check:native`、`pnpm lint`、`pnpm format:check`、`pnpm privacy:setup`、`pnpm check:privacy` 和 `pnpm check:privacy:history` 均通过。文档相对链接和 `git diff HEAD --check` 都已验证。
- [独立的 Dalek 升级](插件包依赖审计.md)恢复了 `pnpm check:rust:deny`。纳入 Web 服务后，工作区解析到 `curve25519-dalek` 5.1.0，四项审计均通过。
- 2026-12-02 拆分服务分支后，在 Windows x64 上通过 `cargo test -p am-web-service --locked`（3 项）、`pnpm --filter @any-music/web test`（7 项）、Web 类型检查、`pnpm build:web`、`pnpm build:web-service` 和 `pnpm check:rust:msrv`。两个 HTML 入口均引用相对路径产物，更新锁文件后仍可构建服务可执行文件。
- 2026-12-02 重新构建前后端发布产物并通过 `pnpm check:web:deployment`。见[自动化部署检查结果](Web部署冒烟检查.md)。

## 本机浏览器验收

2026-12-02 按确认后的开发验收范围，使用 Chrome 158 在同一回环 HTTP 源的 `/music/` 子路径打开两个发布入口。Chrome 将该回环地址识别为安全上下文。Rust 发布可执行文件使用两个合成身份和临时 SQLite 文件。

- 在 `remote.html` 中，A、B 各自创建歌单（`201`）。切换身份后两人均只能读到自己的歌单（`200`）。断开连接时页面清空已显示的歌单。
- A 的短时效令牌先返回 `200`，等待同一个令牌过期后再次连接，返回 `401`，页面显示登录状态已失效。换新令牌返回 `200`，A 的歌单恢复显示。
- Rust 服务使用同一 SQLite 文件停止并重启后，两个身份分别重新连接，各自只读到自己的已保存歌单（`200`）。
- 停止 Rust 服务后，API 路由返回 `502`，同源 `index.html` 仍能打开 Classic。内置曲目返回 `206`，实际播放到 2 秒结束，解码音频信号非零（RMS 0.109、峰值 0.153）。完整刷新后，本地歌单仍显示已保存曲目，重新播放也正常结束。

本机开发验收通过。浏览器请求 `favicon.ico` 时返回 `404`，播放和歌单检查正常完成。

## 本机交付与后续 HTTPS

2026-12-02 用户确定使用本机浏览器和 SQLite 交付。上面的合成账号结果记录现有 Bearer 链路。[Web 本机 SQLite 工作台](Web本机SQLite工作台.md) 记录独立启动和浏览器实测。公网 TLS、真实账号与令牌续期、服务重启和停机场景已移入 [后续 HTTPS 计划](../../../../计划/未来/WebHTTPS部署Chrome验收.md)。

## 提交与 PR 边界

[Rust 审计修复](https://github.com/WindAndDream/any-music/pull/41) 已进入 `develop`。接下来按 Checkout 规范、独立 Web 入口、私有歌单服务的顺序推进。Classic 编辑修复依赖独立入口，HTTPS 冒烟依赖私有歌单服务，本机启动入口复用 Web 入口和歌单服务。各 PR 目标均为 `develop`，合并前需完成独立审阅和当前提交的 CI。

| 主题分支                                 | 范围                                                    |
| ---------------------------------------- | ------------------------------------------------------- |
| `fix/existing-checkout-policy`           | 根指南及双语 Git Flow 规范                              |
| `feature/web-first-workbench-flow`       | 独立 Classic 应用、运行端标识、主题构建及测试           |
| `feature/web-private-playlists`          | A01 归属清单、Rust 服务及测试、`remote.html` 和部署文档 |
| `fix/web-classic-local-playlist-editing` | Classic 歌单持久化及第二首内置曲目                      |
| `feature/web-https-smoke`                | 回环 HTTPS 自动化检查                                   |
| `feature/web-local-sqlite`（拟用）       | 本机启动入口、SQLite 浏览器实测及公网验收计划           |

2026-12-02 的验收记录写于 `codex/web-deployed-https-acceptance` 分支，当时相关改动尚未拆分为审阅批次。
