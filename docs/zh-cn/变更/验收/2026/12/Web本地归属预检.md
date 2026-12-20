---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web 本地归属预检

[English](../../../../../en/changes/acceptance/2026/12/web-local-ownership-preflight.md)

2026-12-02 用合成夹具验证本机 Web Classic 资料库和 Rust SQLite 歌单摘要的只读预检。多用户切换、迁移写入、数据合并、同步和公网 HTTPS 留待后续。[归属判定与预检入口](../../../../板块/Web宿主数据归属.md#只读迁移预检)。

## 数据边界与结果

- Classic 快照由浏览器配置文件和源限定，现有资料库档案 ID 标识该快照。歌单成员按顺序引用资料库曲目 ID。导入作品可保留原作者署名。预检读取一次原始值，检查档案缺失、结构损坏、版本不支持、稳定 ID 重复、曲目引用悬空和配方无效。
- SQLite v1 存储带显式归属的歌单摘要。独立命令离线检查文件缺失、空库、本机安装归属、无归属、归属冲突、损坏或不支持的文件以及未清理的伴随文件。
- 报告只含固定代号与计数。夹具逐项比对预检前后的所有 `localStorage` 键值、数据库目录文件名和文件字节，覆盖已关闭的 WAL 数据库。缺失的输入仍保持缺失。
- Tauri 和 Userscript 核对了共享资料库契约和运行端的存储注入边界，运行端实现未纳入本批。

## 验证

Windows x64，工作区基于 `e52fb1b`，使用 Node.js 24.11.1、pnpm 10.23.0 和 Rust 1.91.1。

| 命令                                                                                                          | 结果                                                           |
| ------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| `pnpm --filter @any-music/web test`                                                                           | 通过 21 项，其中 13 项为 jsdom 浏览器预检用例。                |
| `pnpm --filter @any-music/music-workbench test local-music-library-repository use-local-music-library`        | 通过 26 项共享资料库回归。                                     |
| `pnpm --filter @any-music/web typecheck`、`pnpm --filter @any-music/music-workbench typecheck`                | 均通过。                                                       |
| `cargo test -p am-web-service --locked`                                                                       | 通过 8 项集成测试，其中 4 项为预检命令测试。                   |
| `cargo clippy -p am-web-service --all-targets --locked -- -D warnings`、`cargo fmt -p am-web-service --check` | 均通过。                                                       |
| `pnpm build:web`、`pnpm build:web-service`                                                                    | 均通过。Vite 提示 Classic 入口压缩前的最小化分块约为 2.50 MB。 |
| `pnpm check:native`、`pnpm check:rust:msrv`、`pnpm check:rust:deny`                                           | 均通过。Cargo deny 提示部分依赖存在多个版本。                  |

本批为合成夹具验收，未启动 Chrome 或读取真实用户资料。

`pnpm privacy:setup` 和 `pnpm check:privacy` 均通过。定向 Oxlint、Oxfmt 检查及 `git diff --check` 通过。已核对双语模块和变更文档的 86 处本地链接及锚点。

## 正式迁移前待决策

确定目标用户 ID 和权威存储，明确每个 Classic 浏览器档案与本机 SQLite 安装到目标用户的映射。决定独立保留 SQLite 摘要，还是由用户明确确认其与可播放歌单的对应关系。先解决无归属、归属冲突和悬空引用，再对版本明确的输入验证备份恢复、停写、试运行计数、重启和回滚，最后另行授权写入。[本地多用户计划](../../../../计划/未来/本地多用户.md)。
