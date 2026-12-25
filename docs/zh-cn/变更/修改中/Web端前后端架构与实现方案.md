---
documentType: change-steps
runtimeScope: repository
status: in-progress
---

# Web 端前后端架构拆分与实施步骤

[English](../../../en/changes/in-progress/web-fullstack-architecture-and-plan.md)

在 `feature/web-fullstack` 分支上将 Web 端（`apps/web` + `crates/am-web-service`）从“静态 Classic 演示页 + 孤立远端歌单页”演进为“统一 Classic 工作台 + 分层规范 Rust 后端 + 可迁移关系型数据层”，并同步清理整体 Rust 后端（含 Tauri 存储/状态层）中低风险、高收益的历史实现债。

## 当前进度总览

- [x] **阶段 0**：已有实现低风险治理与护栏补齐（Web 边界检查、Tauri 同步存储异步化与锁收敛、错误头清理）
- [x] **阶段 1**：`am-web-service` 分层重构、SQLite WAL 读写分离模型与 Schema v2 迁移引擎
- [x] **阶段 2**：完整资料库后端 API（歌单全生命周期、曲目与喜欢、播放历史、自定义配方、命名空间偏好）
- [x] **阶段 3**：`apps/web` 前端架构收敛与统一 Classic 工作台服务端接入（含一次性本地迁移导入）
- [x] **阶段 4**：Web 端媒体播放、封面资源与受控音乐源能力闭环
- [ ] **阶段 5**：全链路回归、部署脚本校验与仓库全量门禁验收

**当前状态**：阶段 4 已完成（在 `crates/am-web-service` 新增 Schema v3 `playlist_covers` 表与 v1→v2→v3 / v2→v3 无损前向迁移，离线 `--preflight` 同步兼容 v1–v3；落地基于魔数校验与归属隔离的受控封面接口 `POST /api/v1/covers`、`GET/DELETE /api/v1/covers/{cover_id}` 及 `POST /api/v1/covers/retain`，落实单张 512 KiB / 单用户 8 MiB 配额与已绑定歌单封面保护；新增受控只读服务端音乐源网关契约 `source_gateway.rs` 与 `/api/v1/sources*` 端点并默认空注册表；扩展 `apps/web/src/api/client.ts` 二进制读写并落地 `api/covers.ts`、`api/sources.ts`、服务端/纯静态 `PlaylistCoverCache` 适配器与只读音乐源适配器 `server-source-gateway.ts`，接入 `WebSessionStore` 与 `configureWebWorkbench`；完成同源曲目播放/切歌/Seek、服务端自定义配方编译与导出取消、歌单封面持久化重载与只读音乐源预算自动化测试）。

**下一步**：推进阶段 5（更新 `apps/web/scripts/check-https-deployment.mjs` 部署烟雾脚本、同步双语正式模块文档与本地 `AGENTS.md`、执行仓库全量门禁并移入验收目录）。

---

## 一、务实交付原则与止损边界

为避免在局部高摩擦功能上反复返工导致整个 Web 端迟迟无法验收，本分支严格遵循以下原则：

1. **先跑通闭环、保证无 Bug，再谈高级扩展**：每个阶段都交付可编译、可测试、可独立验证的稳定状态。
2. **彻底复用 Classic 工作台**：Web 前端复用 `@any-music/music-workbench`、`@any-music/ui` 与 `@any-music/theme-default`，只通过 `apps/web` 注入运行时端口，不另起炉灶重写第二套 UI。
3. **单一权威数据源（Server-Authoritative）**：连接服务端模式下，服务端数据库为唯一权威；前端不做长期 `localStorage` ↔ 服务端双向同步，仅提供一次性显式导入迁移，从根源消灭双写冲突与脏数据循环。
4. **止损熔断规则**：若单个细粒度交互或局部优化连续 2 轮修复仍引发回归，立即退回到更简单稳定的原子契约（例如先用整歌单原子提交替代复杂局部拖拽补丁），优先保障核心功能稳定通过测试。

### 本轮明确范围与延后红线

| 领域           | 本轮纳入（优先稳定交付）                                                          | 本轮不死磕 / 延后（防反复返工）                                            |
| -------------- | --------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| 音乐源与插件   | 内置同源测试源 + 可扩展的服务端只读源接口预留；固定 `externalPlugins: 'none'`     | 浏览器端外部 QuickJS/WASM 插件沙箱、复杂反爬签名（如抖音 CDP/Cookie 托管） |
| 身份与鉴权     | 保留 `--local` 本机回环免登 + 外部 RS256 Bearer JWT 验证 + 权限细化               | 自建注册/找回密码/邮件/MFA/多 OAuth Provider 登录流（归属外部身份提供方）  |
| 数据一致性     | 服务端单一权威 + `revision` 乐观并发检查 + 一次性本地迁移导入                     | 离线多端实时双向 Sync、CRDT/游标冲突合并                                   |
| 部署形态       | 单二进制 `am-web-service` + 静态 `apps/web/dist` + SQLite WAL（预留 PG 迁移接口） | Redis/消息队列/多节点分布式会话与对象存储编排                              |
| Tauri 顺带优化 | 低风险、无协议破坏的存储/状态/锁健康度治理                                        | 重写已验收的 `douyin_browser` CDP 驱动与 `plugins/executor`                |

---

## 二、现有架构审计（Web 端 + 整体 Rust 后端）

基于当前仓库实查，识别出以下具体问题与优化机会：

### 2.1 Web 前端（`apps/web`）现状问题

- **双入口体验割裂**：`index.html` 挂载完整 Classic 工作台但仅用同步 `localStorage`（5 MiB 上限、仅两首测试 WAV）；`remote.html`（本地路由 `/local-playlists.html`）是独立的简陋列表页，只支持列举/创建歌单名称，不能加歌、编辑或播放。
- **边界守护遗漏**：`scripts/check-package-boundaries.mjs` 的应用级依赖扫描只覆盖 `['userscript', 'tauri']`，漏掉了 `apps/web`。
- **端口层混杂**：`apps/web/src/platform/` 混放了工作台初始化、同步存储、远程 API 请求和体检逻辑，缺少清晰的 `api/` 客户端分层与运行时模式切换（纯静态离线 / 本机服务 / 远端自托管服务）。

### 2.2 Web 后端（`crates/am-web-service`）现状问题

- **单线程运行时 + 全局单连接互斥锁（高并发/慢写直接 503）**：`src/main.rs` 使用 `#[tokio::main(flavor = "current_thread")]`，`src/http.rs` 用单个 `Arc<Mutex<PlaylistStore>>` 包裹唯一 `rusqlite::Connection`，读写完全互斥且等待锁超时直接返回 `503 Busy`。
- **SQLite 关键性能与一致性 Pragma 缺失**：`src/playlists.rs` 未开启 `WAL`（导致读写阻塞）、未开启 `foreign_keys = ON`、未配置 `synchronous = NORMAL` / `temp_store` / `cache_size`，且无进程排他锁（误启双实例写同一库无保护）。
- **重名检查采用全表扫描 + 应用层循环**：`PlaylistStore::create` 每次写入都 `SELECT name FROM playlists WHERE owner = ?` 拉出全部歌单在 Rust 循环做 NFKC + lowercase 比较，既是 O(N) 性能隐患，又缺少数据库级唯一约束兜底。
- **零分层耦合与不可扩展路由**：`playlists.rs` 同时耦合了 DTO 反序列化、业务规范化校验、权限检查、事务控制与 SQL；`http.rs` 用 `any(playlists_route)` 单入口手工分支 `Method`；`error.rs` 在 `MethodNotAllowed` 里硬编码了 `Allow: GET, POST`。
- **Schema 无法平滑演进**：当前只有 `(APPLICATION_ID, 1)` 硬校验和单张 `playlists` 表，缺少 `schema_migrations` 版本化迁移机制，无法承接完整资料库（曲目、歌单曲目顺序、喜欢、历史、自定义配方、偏好命名空间）。

### 2.3 整体后端（`apps/tauri/src-tauri` 与 `crates/*`）同步审计发现

为顺带提升整体 Rust 后端质量，区分**低风险高收益（本分支顺带做）**与**高回归风险（登记延后，不死磕）**：

| 编号   | 位置                                                                  | 实查问题                                                                                                                                                                                                       | 处理策略                                                                                                                                                  |
| ------ | --------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **B1** | `apps/tauri/src-tauri/src/storage/product.rs`                         | `save_product_data` / `load_product_data` 为**同步** `#[tauri::command]`，32 MiB 读写与 `sync_all` 会阻塞调用线程（macOS 上为 AppKit 主线程）；使用进程全局 `static PRODUCT_WRITE: Mutex<()>` 不利于测试隔离。 | **阶段 0 顺带优化**：改为 `async` + `spawn_blocking`（与同文件 `sidebar_collapse_preference` 对齐），锁移入 `RuntimeState`，IPC 契约与磁盘格式不变。      |
| **B2** | `apps/tauri/src-tauri/src/state.rs` 及 `storage/resource_cache.rs`    | 生产路径存在多处 `.lock().unwrap()`（如 `state.rs` L142、`resource_cache.rs` L167/203），Mutex poisoned 会引发级联 panic；`RuntimeState` 平铺 21 个字段与 12 个锁。                                            | **阶段 0 顺带优化**：收敛统一的 lock helper 消除生产路径 `.unwrap()`；按阶段渐进把非跨模块字段归组，不破坏现有命令接口。                                  |
| **B3** | 跨端 SQLite 打开/校验逻辑                                             | `am-web-service`、`tauri/storage/plugins.rs`、`tauri/storage/resource_cache.rs` 三处各写一套 SQLite 打开、Pragma、版本号与锁保护逻辑。                                                                         | **阶段 1 统一规范**：先在 `am-web-service` 落地标准 SQLite 引擎封装与迁移器；待稳定且 Tauri 有明确复用迁移批次时，再提取零污染的 `crates/am-sqlite-kit`。 |
| **B4** | `apps/tauri/src-tauri/src/storage/plugins.rs`                         | 每次 `PluginStore::transaction` 全量加载 17 张表到内存，提交时把 17 张表全量 `DELETE` 再重插，存在写放大。                                                                                                     | **登记延后**：涉及插件权威事务与崩溃恢复测试矩阵，不与 Web 交付耦合，避免引发桌面插件回归。                                                               |
| **B5** | `apps/tauri/src-tauri/src/browser/douyin_browser/` 等 30–60 KB 大文件 | `search.rs`（63 KB）、`douyin_browser.rs`（61 KB）、`plugins/executor.rs`（37 KB）体积偏大。                                                                                                                   | **登记延后**：均属已验收的高耦合平台/隔离驱动，无直接需求时不盲目拆分。                                                                                   |

---

## 三、目标架构拆分

### 3.1 前后端多端架构体系对照

| 维度          | Userscript (`apps/userscript`)                      | Tauri (`apps/tauri`)                                     | Web (`apps/web` + `crates/am-web-service`)                                         |
| ------------- | --------------------------------------------------- | -------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| 共享业务与 UI | `core` + `music-workbench` + `ui` + `theme-default` | 同左                                                     | **同左（完全复用 Classic，不再维护分立简化页）**                                   |
| 权威数据归属  | 浏览器管理器 `GM.*` 分代存储                        | 本地 `product.json` + WebView 镜像                       | **服务端数据库（SQLite WAL / 可迁 PG）**；纯静态模式退回 `localStorage`            |
| 后端形态      | 无独立后端                                          | 进程内 Rust IPC 宿主（原生能力、CDP、Keyring、插件沙箱） | **独立 HTTP 服务进程**（多请求并发、无状态鉴权、多租户隔离）                       |
| 依赖边界      | 禁止导入 Tauri/Node/Web                             | 独立依赖插件权威 crates                                  | 严格与 `tauri` / `am-plugin-*` / `keyring` 隔离（`check-rust-workspace.mjs` 守护） |

### 3.2 Web 前端目标目录拆分（`apps/web/src/`）

收敛单一 Classic 主入口，通过运行时模式探测自动适配 **3 种运行模式**：`standalone`（纯静态 `localStorage`）、`local-service`（`--local` 本机 SQLite 服务）、`remote-service`（HTTPS + Bearer Token 自托管服务）。

```text
apps/web/src/
├── main.ts                          # 唯一主入口（处理 ?preflight=ownership 与应用挂载）
├── app/
│   ├── runtime-mode.ts              # 探测 standalone / local-service / remote-service 模式
│   └── mount-workbench.ts           # 装配 Pinia、样式与 Classic 工作台
├── api/                             # 纯 TypeScript HTTP 客户端（无 Vue 依赖、统一错误解码与超时取消）
│   ├── client.ts                    # fetch 封装、Bearer 注入、AppErrorState 还原、AbortSignal
│   ├── health.ts                    # /api/v1/health 探测
│   ├── library.ts                   # /api/v1/library 读写、喜欢、历史、自定义配方
│   └── playlists.ts                 # /api/v1/playlists CRUD、曲目增删与重排
├── platform/                        # WorkbenchRuntime 端口实现
│   ├── configure-web-workbench.ts   # 组装运行端端口与内置主题/测试源
│   ├── web-storage.ts               # standalone 模式 localStorage 适配器
│   ├── server-storage-bridge.ts     # 服务端权威存储桥接（Hydrate + 异步串行提交 + 冲突恢复提示）
│   ├── session-store.ts             # 内存态连接会话（Token/能力矩阵，不落明文到 localStorage）
│   ├── same-origin-media-http.ts    # 受控同源媒体请求端口
│   └── ownership-preflight.ts       # 只读迁移前体检
├── features/
│   ├── music-sources/               # 内置测试源 & 未来受控 Web 源适配
│   ├── plugins/                     # 内置主题注册
│   └── server-connection/           # 嵌入工作台/顶栏的连接状态、Token 登录与一次性本地迁移导入对话框
└── styles/
    └── app.css
```

> 兼容说明：`remote.html` 在过渡期可保留为轻量重定向/提示入口指向主工作台的服务端连接视图，避免现有部署书签失效；待新入口稳定验收后再决定是否移除。

### 3.3 Web 后端目标目录拆分（`crates/am-web-service/src/`）

采用清晰实用的 **4 层纵向分层 + 领域模块化**，严格遵守依赖方向 `http -> service -> domain` 与 `repository -> domain`，避免过度抽象：

```text
crates/am-web-service/src/
├── main.rs                          # 极薄入口：CLI (--local / --preflight / server) + 优雅停机
├── lib.rs                           # 仅导出集成测试与嵌入所需的公共装配入口
├── config.rs                        # 环境变量与路径校验、默认预算、安全边界检查
├── error.rs                         # 统一 ServiceError -> AppErrorState JSON 映射（去除硬编码 Allow）
├── auth/
│   ├── mod.rs                       # Actor、细粒度 Permission、IdentityMode (Bearer / Local)
│   └── jwt.rs                       # RS256 at+jwt 校验、Issuer/Audience/Age 检查、Bindings 加载
├── domain/                          # 纯领域模型与校验规则（零 HTTP / 零 SQL 依赖）
│   ├── mod.rs
│   ├── normalization.rs             # NFKC、空白折叠、UTF-16 长度与大小写规范键
│   ├── track.rs                     # Track / LibraryTrackRecord / CustomTrackAsset 边界校验
│   ├── playlist.rs                  # Playlist 校验规则与上限常量
│   └── library.rs                   # 快照投影、历史裁剪与稳定 ID 规则
├── repository/                      # 持久化抽象与实现（支持未来无痛迁移至 PostgreSQL）
│   ├── mod.rs                       # Repository trait 定义 + 乐观锁冲突/唯一冲突语义错误
│   ├── sqlite/
│   │   ├── mod.rs                   # 连接池（只读连接池 + 单写者串行通道）、WAL Pragma、进程锁
│   │   ├── migrations.rs            # schema_migrations 表管理与前向迁移执行器
│   │   ├── sql/                     # 内嵌 SQL 迁移脚本（0001_v1_baseline.sql, 0002_library_v2.sql）
│   │   ├── user_repo.rs
│   │   ├── playlist_repo.rs
│   │   └── library_repo.rs
│   └── preflight.rs                 # 离线只读体检（兼容 v1 与 v2 Schema，识别未 checkpoint 的 WAL）
├── service/                         # 应用服务层（权限校验、事务边界编排、幂等与版本控制）
│   ├── mod.rs
│   ├── playlist_service.rs
│   └── library_service.rs
└── http/                            # Axum 传输层（Router、Middleware、Extractor、Handler）
    ├── mod.rs                       # Router 装配、公共安全头、Body 大小限制、请求超时
    ├── extractors.rs                # AuthenticatedActor、BoundedJson<T> 提取器
    ├── health.rs                    # GET /api/v1/health（返回运行模式与版本，不泄露隐私）
    ├── playlists.rs                 # /api/v1/playlists 与 /api/v1/playlists/{id}/tracks
    ├── library.rs                   # /api/v1/library、/tracks、/favorites、/history、/namespaces
    └── static_files.rs              # --local 模式静态托管与 Host/Sec-Fetch-Site 保护
```

---

## 四、后端数据库架构设计

### 4.1 引擎策略与可迁移性（SQLite 优先，PostgreSQL 平滑可迁）

- **默认引擎**：继续使用嵌入式 **SQLite 3（`rusqlite` bundled）**，满足单机 `--local` 与轻量自托管的零运维部署体验，不引入外部数据库服务依赖。
- **可迁移性设计规范**（确保未来切 PostgreSQL 只需新增 `repository/postgres/` 实现，零改动业务与 HTTP 层）：
  1. **Trait 隔离**：`service/` 仅依赖 `repository` trait，绝不出现 `rusqlite::Connection` / `rusqlite::Error`。
  2. **标准 SQL 约束**：
     - 显式业务主键（`TEXT` 稳定 ID），不依赖 SQLite 隐式 `rowid`。
     - 时间戳统一 `INTEGER`（Unix 毫秒 `*_at_ms`）；布尔统一 `INTEGER CHECK (col IN (0, 1))`。
     - 禁止使用 `INSERT OR REPLACE`（会触发隐式删除与级联误删），统一用标准 `ON CONFLICT (...) DO UPDATE`。
     - JSON 仅用于低基数内嵌值对象（如 `artists_json`、`recipe_json`、`value_json`），所有检索/排序/唯一性/外键条件必须落在结构化列与索引上。
  3. **前向版本化迁移**：保留 `PRAGMA application_id = 0x414d5750` 防误开其他软件数据库，同时建立 `schema_migrations` 审计表与递增 `user_version`，每次启动在 `BEGIN IMMEDIATE` 事务内幂等校验并顺序执行未应用的 SQL 迁移。

### 4.2 并发与性能设计（根治单锁 503 瓶颈）

1. **多线程 Tokio 运行时**：将 `main.rs` 改为标准多线程 `#[tokio::main]`（配置适度 worker 线程），避免阻塞任务饿死事件循环。
2. **WAL 读写分离连接架构**：
   - 初始化 Pragma：
     ```sql
     PRAGMA journal_mode = WAL;
     PRAGMA synchronous = NORMAL;
     PRAGMA foreign_keys = ON;
     PRAGMA busy_timeout = 5000;
     PRAGMA temp_store = MEMORY;
     PRAGMA cache_size = -8192;
     ```
   - **只读连接池**：打开 2~4 条 `SQLITE_OPEN_READ_ONLY` 连接供所有 `GET` 查询并发读取，**读写不再互相阻塞**。
   - **单写者串行通道**：所有写事务通过唯一写连接（`tokio::sync::Mutex<Connection>` + `BEGIN IMMEDIATE`）串行执行；所有数据校验、NFKC 归一化、JSON 解析必须在拿写锁之前完成，使写锁持有时间压缩到毫秒级。
3. **进程级排他锁与优雅停机**：
   - 启动时对同目录 `<db>.lock` 获取排他文件锁，阻止双进程误写同一库。
   - 进程收到 `SIGINT`/`SIGTERM` 停机时，关闭读池并在写连接上执行 `PRAGMA wal_checkpoint(TRUNCATE)`，确保正常停机后不残留 `-wal`/`-shm` 边车文件，与离线 `--preflight` 完美兼容。

### 4.3 核心表结构设计（Schema v2）

严格遵守 Any Music 数据所有权边界：**只持久化稳定曲目身份、歌单结构、自定义拼接源配方与必要操作元数据；绝不持久化短时播放 URL、Blob URL、媒体字节或来源账号凭证。**

```mermaid
erDiagram
    users ||--o{ user_identity_bindings : "maps external subject"
    users ||--o{ tracks : "owns"
    users ||--o{ playlists : "owns"
    users ||--o{ user_kv_namespaces : "owns scoped state"
    playlists ||--o{ playlist_tracks : "contains ordered"
    tracks ||--o{ playlist_tracks : "referenced by"
    tracks ||--o| custom_tracks : "published recipe"
    tracks ||--o| playback_history : "latest play record"
```

| 表名                     | 主键                                | 核心列与约束                                                                                                                                                                                                                                                                                                                                | 关键索引与设计目的                                                                                                                                           |
| ------------------------ | ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `schema_migrations`      | `version`                           | `name`, `checksum`, `applied_at_ms`                                                                                                                                                                                                                                                                                                         | 迁移审计与篡改校验                                                                                                                                           |
| `users`                  | `id`                                | `display_name`, `library_revision`, `history_limit CHECK(1..=500)`, `created_at_ms`, `updated_at_ms`, `deleted_at_ms`                                                                                                                                                                                                                       | 多租户隔离根；`deleted_at_ms` 支持用户 ID 退役，防止旧写入复活已删用户；`library_revision` 支撑整库乐观锁与 ETag                                             |
| `user_identity_bindings` | `(issuer, subject)`                 | `user_id FK->users(id)`, `permissions_json`, `revoked_at_ms`, `created_at_ms`                                                                                                                                                                                                                                                               | 外部主体与本地用户解耦，支持按需扩展动态吊销                                                                                                                 |
| `tracks`                 | `(owner_id, track_id)`              | `plugin_id`, `media_kind CHECK('video','audio','custom')`, `resource_id`, `part_id`, `page_url`, `title`, `custom_name`, `artwork_url`, `duration_ms`, `source_duration_ms`, `published_at_ms`, `description`, `artists_json`, `source_tags_json`, `statistics_json`, `acquisition_json`, `favorited_at_ms`, `added_at_ms`, `updated_at_ms` | 部分索引 `idx_tracks_owner_fav (owner_id, favorited_at_ms DESC) WHERE favorited_at_ms IS NOT NULL` 加速“我的喜欢”；`idx_tracks_owner_updated` 加速资料库排序 |
| `playlists`              | `(owner_id, id)`                    | `sort_order`, `name`, `name_normalized`, `description`, `cover_ref`, `revision`, `created_at_ms`, `updated_at_ms`                                                                                                                                                                                                                           | 复合唯一索引 `UNIQUE(owner_id, name_normalized)` **用 O(log N) 索引与 DB 约束彻底替代 O(N) 全表扫描查重**；`revision` 防止多标签页静默覆盖                   |
| `playlist_tracks`        | `(owner_id, playlist_id, track_id)` | `position`, `added_at_ms`, **复合外键** `(owner_id, playlist_id)` 与 `(owner_id, track_id)` `ON DELETE CASCADE`                                                                                                                                                                                                                             | 联合外键从数据库引擎层**杜绝跨用户越权引用与悬空 `track_id`**；`idx_playlist_tracks_order (owner_id, playlist_id, position)` 加速有序读取                    |
| `custom_tracks`          | `(owner_id, track_id)`              | `version`, `recipe_json`, `creator_json`, `source_credits_json`, `created_at_ms`, 复合外键 `-> tracks ON DELETE CASCADE`                                                                                                                                                                                                                    | 对应 `PublishedCustomTrackAsset`，只存源配方，不存运行时编译缓存 `compiledSegments`                                                                          |
| `playback_history`       | `(owner_id, track_id)`              | `entry_id`, `started_at_ms`, `updated_at_ms`, `position_ms`, `duration_ms`, `completed CHECK(0,1)`, `completed_at_ms`, `play_count`, `custom_track_version`, 复合外键 `-> tracks ON DELETE CASCADE`                                                                                                                                         | `idx_history_owner_recent (owner_id, updated_at_ms DESC)` 加速查询与按 `history_limit` 裁剪旧记录                                                            |
| `user_kv_namespaces`     | `(owner_id, namespace, key)`        | `value_json`, `revision`, `updated_at_ms`, 外键 `-> users(id)`                                                                                                                                                                                                                                                                              | 物理隔离宿主核心表与插件/会话命名空间（如 `shell`、`playback-queue`、`plugin:feature.tags`、`plugin:feature.composer`），新增偏好无需改核心表                |

### 4.4 v1 → v2 无损迁移策略

- 检测到现有 v1 数据库（`application_id = 0x414d5750` 且 `user_version = 1`）时，迁移器在单个 `BEGIN IMMEDIATE` 事务中执行：
  1. 从旧 `playlists.owner` 去重生成初始 `users` 记录；
  2. 创建 v2 新表与索引；
  3. 读取旧 `playlists` 行，在 Rust 迁移步骤中计算每行 `name_normalized`（与现有 `normalize_name().to_lowercase()` 完全一致，若历史脏数据出现极罕见重名冲突则直接中止迁移并报错，绝不静默丢数据）；
  4. 写入新 `playlists` 表，移除旧表并写入 `schema_migrations` 记录，升级 `user_version = 2`。
- 离线 `--preflight` 同步升级，能够明确区分并体检 v1 与 v2 数据库。

---

## 五、分阶段实施步骤与验收标准

按“6 个中等粒度阶段”推进，每阶段独立可测、独立可提交，避免单步过碎或过重。

### 阶段 0：已有实现低风险治理与护栏补齐

- **目标**：先清理已有代码中的基础隐患与检查盲区，为后续开发建立干净基线。
- **核心工作**：
  1. 在 `scripts/check-package-boundaries.mjs` 中将 `web` 加入应用边界检查列表（与 `userscript`、`tauri` 对齐）。
  2. 修复 `crates/am-web-service/src/error.rs` 中 `MethodNotAllowed` 硬编码 `Allow: GET, POST` 的问题，改为由路由/错误携带实际允许方法。
  3. 顺带优化 Tauri 后端低风险项（B1、B2）：将 `apps/tauri/src-tauri/src/storage/product.rs` 的 `load_product_data`/`save_product_data` 改造为 `async` + `spawn_blocking` 并将写锁收敛至 `RuntimeState`；为 `state.rs` 关键路径引入统一 lock 错误辅助，消除生产路径 `.lock().unwrap()`。
- **验收标准**：`pnpm lint`、`pnpm test`、`cargo test --workspace --locked`、`pnpm check:native` 全绿，现有 Web 与 Tauri 行为零破坏。

### 阶段 1：`am-web-service` 分层重构与数据库 Schema v2 迁移引擎

- **目标**：搭好 Web 后端骨架、WAL 并发连接池、进程排他锁、前向迁移器与 `/api/v1/health`，同时保持既有 `/api/v1/playlists` 接口 100% 兼容。
- **核心工作**：
  1. 按第三节目录拆分 `config`、`auth`、`domain`、`repository`、`service`、`http`。
  2. `main.rs` 切换多线程 Tokio 运行时，启动时获取 `<db>.lock` 进程锁，停机时执行 `PRAGMA wal_checkpoint(TRUNCATE)`。
  3. 实现 SQLite WAL 读写分离封装（只读连接池 + 单写通道）及 `schema_migrations` 执行器，完成 v1 → v2 无损迁移与所有 v2 表/索引创建。
  4. 升级 `preflight.rs` 兼容 v1/v2 只读离线体检；新增 `GET /api/v1/health` 端点。
- **验收标准**：
  - 现有 `crates/am-web-service/tests/playlists.rs` 与 `tests/preflight.rs` 全部通过；
  - 新增迁移测试（空库建 v2、真实 v1 样本无损升 v2、重名唯一约束 DB 级生效、并发读写不再触发 503、优雅停机无残留 WAL 边车）。

### 阶段 2：完整资料库后端 API 与权限矩阵

- **目标**：提供支撑 Classic 工作台全功能所需的 RESTful API（覆盖歌单、曲目、喜欢、播放历史、自定义配方与命名空间偏好）。
- **核心工作**：
  1. 扩展 `Permission` 枚举（保持向后兼容：`playlists:read` / `playlists:create` 仍生效，新增 `playlists:write`、`library:read`、`library:write`；`--local` 安装主体默认拥有全量本地权限）。
  2. 实现核心端点（全部使用 `Cache-Control: no-store`、统一 `AppErrorState` 错误体、有界 JSON 体积限制）：
     - `GET /api/v1/library`：一次性拉取当前用户的稳定资料库视图（`profile`, `settings`, `tracks`, `playlists`, `history`, `customTracks`, `revision`），支持 `If-None-Match` / `ETag`。
     - `GET/POST /api/v1/playlists`、`PATCH/DELETE /api/v1/playlists/{id}`、`PUT /api/v1/playlists/{id}/tracks`（原子更新歌单曲目集合与顺序，带 `expectedRevision` 乐观并发检查）。
     - `PUT/DELETE /api/v1/library/tracks/{trackId}`（保存曲目元数据/自定义名/喜欢切换）及批量导入接口 `POST /api/v1/library/import`（用于一次性迁移旧 `localStorage` 数据）。
     - `PUT /api/v1/library/history/{trackId}`（写入并自动按 `history_limit` 裁剪）、`PATCH /api/v1/library/settings`。
     - `GET/PUT/DELETE /api/v1/namespaces/{namespace}/{key}`（支撑插件/队列/Shell 偏好持久化，带体积上限）。
- **验收标准**：
  - 覆盖集成测试：跨用户隔离（A 用户绝不可读写/引用 B 用户曲目与歌单）、乐观锁冲突返回明确可恢复错误码、超限/非法字段拦截、服务重启后完整资料库恢复。

### 阶段 3：`apps/web` 架构收敛与统一 Classic 工作台接入服务端

- **目标**：让用户打开 Web 端即可直接在完整 Classic 界面中读写后端 SQLite/服务端资料库，不再停留在 `localStorage` 与孤立简陋页。
- **核心工作**：
  1. 按第三节整理 `apps/web/src/`，拆分 `api/` 客户端层与 `app/runtime-mode.ts`（自动探测 `/api/v1/health` 区分 `standalone` / `local-service` / `remote-service`）。
  2. 实现 `server-storage-bridge.ts`：
     - 启动 Hydrate：在挂载 Classic 前从 `/api/v1/library` 拉取权威资料库到内存镜像，向 `WorkbenchRuntime.storage` 提供同步读取语义；
     - 写入同步：将工作台变更通过串行异步队列映射到对应后端细粒度 API（歌单变更走 `/playlists`，资料库变更走 `/library`，偏好走 `/namespaces`），遇到乐观锁冲突或网络失败通过标准 `AppError` 提示并支持刷新重载。
  3. 在 Classic 宿主层提供轻量的**服务端连接与一次性本地迁移入口**：
     - `remote-service` 模式支持输入/断开 Bearer Token（Token 仅存内存，断开即清空并中止请求）；
     - 检测到浏览器 `any-music:web:local-library:v1` 存在旧数据时，提供显式“导入到当前服务端资料库”按钮（一次性原子导入，不启用双写同步）。
  4. 调整 `--local` 启动默认跳转至统一 Classic 入口（`/` → `/index.html`），并保留 `/remote.html` / `/local-playlists.html` 的兼容引导，避免破坏既有书签。
- **验收标准**：
  - `pnpm --filter @any-music/web test`、`typecheck`、`build:web` 全部通过；
  - 自动化集成测试覆盖：纯静态 `standalone` 模式回归、本机服务模式刷新/重启持久化、远端 Token 认证/断开清理、并发写入与错误反馈。

### 阶段 4：Web 端媒体播放、封面资源与受控音乐源闭环

- **目标**：确保 Web 端在统一工作台下稳定完成歌单播放、封面展示与可扩展的音乐源接入，同时守住“不死磕反爬/沙箱”的红线。
- **核心工作**：
  1. 固化同源测试源（`test-track-source.ts`）与自定义拼接歌曲（`audio-composition`）在服务端模式下的完整播放、切歌、Seek、导出与取消清理行为。
  2. 为歌单本地上传封面提供受控服务端存储与读取策略（仅存稳定 `coverRef`，严格限制 MIME、字节上限与归属校验，不暴露任意文件路径）。
  3. 预留受控的服务端音乐源只读网关扩展接口契约（仅定义清晰 Port 与预算模型，不强行在本阶段堆砌高风控三方平台登录/抓包实现）。
- **验收标准**：
  - 曲目播放、自定义拼接配方保存与重放、封面上传/读取/删除与跨用户隔离均通过自动化测试。

### 阶段 5：端到端联调、部署校验与仓库全量门禁验收

- **目标**：更新部署烟雾检查、双语正式模块文档并跑通全部提交前质量门禁。
- **核心工作**：
  1. 更新 `apps/web/scripts/check-https-deployment.mjs`，覆盖新健康检查、v2 资料库接口与重启恢复。
  2. 同步更新模块契约文档（`docs/en/modules/web.md`、`docs/zh-cn/板块/Web工作台.md`、`docs/en/modules/web-host-ownership.md`、`docs/zh-cn/板块/Web宿主数据归属.md` 及相关 `AGENTS.md`）。
  3. 从仓库根目录执行全量检查：
     - `pnpm check:privacy`、`pnpm check:privacy:history`
     - `pnpm test`、`pnpm typecheck`、`pnpm lint`、`pnpm format:check`、`pnpm build`
     - `pnpm check:native`、`pnpm check:rust:boundaries`、`pnpm check:rust:msrv`、`pnpm check:rust:deny`
     - `pnpm check:web:deployment`
  4. 整理验收记录并移至 `docs/en/changes/acceptance/` 与 `docs/zh-cn/变更/验收/`（若需实机浏览器联调，待用户显式授权后执行）。

---

## 六、开工前待确认的 3 个关键决策

1. **入口收敛方式**：`--local` 模式下是否同意将 `/` 默认直接进入统一 Classic 工作台（后端 SQLite 驱动），同时让 `/remote.html` 与 `/local-playlists.html` 退为兼容跳转页？
2. **Tauri 顺带优化范围**：阶段 0 计划顺带优化 Tauri 的 `storage/product.rs`（改为 `async` + `spawn_blocking` + 锁归入 `RuntimeState`）与消除 `state.rs` 关键路径 `.lock().unwrap()`，而 `plugins.rs` 17 表重写和 `douyin_browser` 大文件拆分延后另开分支——是否认可此边界？
3. **Web 端音乐源定位**：本分支是否按“先跑通完整资料库 + 同源测试源 + 自定义拼接 + 歌单封面，暂不死磕第三方平台反爬/账号代理”执行，待核心全栈验收后再按需单独接入某个具体公开源？
