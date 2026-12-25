---
documentType: change-acceptance
runtimeScope: repository
status: passed
---

# Web 端前后端架构拆分与统一 Classic 工作台

[English](../../../../../en/changes/acceptance/2026/12/web-fullstack-architecture.md)

将 `apps/web` 收敛为服务端单一权威的统一 Classic 工作台（`index.html`），将 `crates/am-web-service` 重构为基于 SQLite WAL 与版本化前向迁移（Schema v3）的分层 Rust HTTP 服务，并同步完成 Tauri 存储锁健康度与 Web 包边界检查治理。

## 已实现改动

- **阶段 0 — 边界护栏与 Rust 存储治理**：在 `scripts/check-package-boundaries.mjs` 纳入 `apps/web`；移除 `crates/am-web-service/src/error.rs` 中硬编码的 `Allow: GET, POST` 并按路由返回精确允许方法；将 `apps/tauri/src-tauri/src/storage/product.rs` 的 `load_product_data` / `save_product_data` 改造为 `async` + `spawn_blocking`，锁收敛至 `RuntimeState` 并消除生产路径 `.lock().unwrap()`。
- **阶段 1 — 分层后端、SQLite WAL 连接池与迁移引擎**：将 `crates/am-web-service` 按 `config`、`auth`、`domain`、`repository`、`service`、`http` 分层并切换多线程 Tokio；实现 4 读连接池 + 单写者串行通道（`BEGIN IMMEDIATE`、`foreign_keys = ON`、`busy_timeout = 5s`、`<db>.lock` 排他进程锁与优雅停机 `PRAGMA wal_checkpoint(TRUNCATE)`）、`schema_migrations` 前向迁移器、v1 → v2 无损升级、`GET /api/v1/health` 与 v1/v2 离线 `--preflight`。
- **阶段 2 — 完整资料库 REST API 与权限矩阵**：扩展 `Permission`（`playlists:read`、`playlists:create`、`playlists:write`、`library:read`、`library:write`）并在 `--local` 授予本机全量权限；实现 `/api/v1/library`、`/api/v1/library/tracks/{track_id}`、`/api/v1/library/import`、`/api/v1/library/history*`、`/api/v1/library/settings`、`/api/v1/playlists*`（排序/更新/删除/曲目）与 `/api/v1/namespaces/{namespace}*`，落实 `owner_id` 复合外键、`ETag`/`If-None-Match`、乐观并发与有界 JSON 请求体。
- **阶段 3 — 统一 Classic 工作台与服务端存储桥接**：整理 `apps/web/src/` 为 `app/`、`api/`、`platform/`、`features/`；落地基于 `/api/v1/health` 的运行模式自动探测（`standalone`、`local-service`、`remote-service`）、`ServerStorageBridge`、内存态 `WebSessionStore` 与一次性显式本地导入；`--local` 根路径 `/` 重定向至 `/index.html`，`remote.html` 与 `/local-playlists.html` 退为轻量兼容跳转页。
- **阶段 4 — 媒体播放、受控封面存储与受控只读音乐源网关**：新增 Schema v3 `playlist_covers` 表及 v1/v2 → v3 前向迁移（离线 `--preflight` 兼容 v1–v3）；落地魔数校验与归属隔离的 `/api/v1/covers*` 接口（单张 512 KiB、单用户 200 张与 8 MiB 配额、已引用封面删除保护）及默认空注册表的只读 `/api/v1/sources*` 网关契约；接入 `PlaylistCoverCache` 与 `server-source-gateway.ts` 至 `WebSessionStore` 与 `configureWebWorkbench`。
- **阶段 5 — 部署冒烟脚本与正式文档同步**：升级 `apps/web/scripts/check-https-deployment.mjs` 转发 `/music/api/v1/*`，覆盖 `/api/v1/health`、v2/v3 资料库/歌单/封面/命名空间/音乐源全接口、跨用户隔离、权限矩阵、过期令牌 `401`、停机 `502` 与静态 WAV 回退及重启恢复；同步更新 [Web 工作台](../../../../板块/Web工作台.md)、[本地用户与 Web 宿主数据归属](../../../../板块/Web宿主数据归属.md) 及本地 `AGENTS.md`。

## 验收状态

- [x] **针对性自动化测试**：`pnpm --filter @any-music/web test`（11 个测试文件，41 项测试）、`cargo test -p am-web-service --locked`（22 项集成测试）以及 `cargo test --workspace --locked`（含 `any-music-tauri` 204 项测试）。
- [x] **HTTPS 部署冒烟检查**：`pnpm build:web`、`pnpm build:web-service` 与 `pnpm check:web:deployment`（`PATH` 包含 OpenSSL 3.5.7，临时回环 HTTPS `/music/` 子路径通过）。
- [x] **仓库全量质量门禁**：`pnpm check:privacy`、`pnpm check:privacy:history`、`pnpm lint`、`pnpm format:check`、`pnpm typecheck`、`pnpm test`、`pnpm build`、`pnpm check:native`、`pnpm check:rust:boundaries`、`pnpm check:rust:msrv`（Rust 1.90.0）与 `pnpm check:rust:deny` 全部通过。
- [x] **实机浏览器联调验收（2026-12-25，Windows x64，全程零控制台报错）**：
  - **本机 SQLite（`am-web-service --local apps/web/dist`，`http://127.0.0.1:8787/`）**：`/` 自动重定向至 `/index.html` 并以 `本机 SQLite 服务模式` 挂载 Classic；在**发现**搜索 `同源测试` 并完成两首内置 WAV 曲目的播放、切歌与进度拖拽（`206 Partial Content`）；创建歌单并上传合成 PNG 封面（`POST /api/v1/covers` `201`，确认裁剪后卡片封面清晰渲染）且加入两首曲目；`/local-playlists.html` 自动跳回 `/index.html`。
  - **纯静态回退、服务重启恢复与一次性本地导入**：同源切换为纯静态托管（`/api/v1/health` 返回 `404`）后进入 `纯静态浏览器模式` 并在浏览器 `localStorage` 创建本地歌单；随后使用同一 SQLite 文件重启 `am-web-service --local`，原 SQLite 歌单、2 首曲目、上传封面（`GET /api/v1/covers/{id}` `200`）与 2 条播放历史全部恢复；在**服务端连接**点击 `导入到当前服务端资料库`（`POST /api/v1/library/import` `200`）后成功合并展示两张歌单。
  - **远端 Bearer 子路径流程（回环反代 + Bearer 模式 `am-web-service`，`/music/` 子路径）**：访问 `/music/remote.html` 自动跳转 `/music/index.html?connect=remote` 并弹出 `远程自托管服务模式` 连接面板；使用合成 RS256 Bearer 令牌连接成功后创建远端歌单（`POST /music/api/v1/playlists` `201`），点击 `断开连接` 后工作台状态立即清空，再次输入令牌重连后远端歌单完整恢复。

公网真实 TLS 证书与外部身份提供方令牌续期验收仍在[未来公网部署检查](../../../../计划/未来/WebHTTPS部署Chrome验收.md)中独立跟进。
