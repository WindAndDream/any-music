---
documentType: module-contract
runtimeScope: repository
---

# Web 工作台

[English](../../en/modules/web.md)

`apps/web` 通过单一主入口（`index.html`）挂载共享内嵌工作台和 Classic 完整主题（`@any-music/music-workbench`、`@any-music/ui`、`@any-music/theme-default`）。启动时由 `bootstrapWebWorkbench` 探测 `GET ./api/v1/health`，自动区分三种运行模式：

- `standalone`：纯静态托管（无后端服务）。将稳定工作台值写入当前源 `localStorage` 的 `any-music:web:` 命名空间，歌单封面保存在浏览器内存缓存中。
- `local-service`：本机回环 `am-web-service --local`。挂载前从 SQLite 拉取权威资料库和 `workbench` 命名空间，变更经 `ServerStorageBridge` 与服务端 `PlaylistCoverCache` 串行落盘。
- `remote-service`：托管 HTTPS 与外部签发 RS256 Bearer JWT 模式。通过内存会话（`WebSessionStore`，支持 `?connect=remote` 自动弹出连接面板）连接服务端资料库；断开时清空内存数据并中止在途请求。

在 `local-service` 与 `remote-service` 下，服务端数据库为唯一权威数据源，不做长期 `localStorage` ↔ 服务端双向同步。当浏览器存在历史 `any-music:web:local-library:v1` 数据时，连接面板提供显式一次性导入（`POST /api/v1/library/import`）。旧书签入口 `remote.html` 与 `--local` 下的 `/local-playlists.html` 保留为轻量兼容跳转页，引导进入统一 Classic 工作台（本机跳转 `./index.html`，远端跳转 `./index.html?connect=remote`，附加 `?stay=1` 可暂停自动跳转）。

应用内置两首可区分的两秒合成 WAV 曲目（`test-track.wav`、`test-high-tone.wav`）。在 Classic 打开**发现**，搜索**同源测试**，点击**查看歌曲**即可播放。在**我的歌单**创建歌单，从曲目的**操作**菜单加入歌单，在**歌单信息**中改名、修改简介或上传受控封面，拖动封面排序、制作 `audio-composition` 自定义拼接曲目，或通过**操作器**批量移除。纯静态 `standalone` 模式下发生 `localStorage` 配额不足时，Classic 会展示 `storage-write-failed`（`AM-5002`），并在页面保留当前修改供重试。

内置测试来源按需将每首曲目的稳定身份解析为构建内同源 URL，共享音频元素优先尝试原生播放；HTTP 回退端口仅允许对这两个资源发起 GET，支持有界读取与取消，并拒绝重定向。自定义拼接曲目只持久化稳定源配方，播放与导出时按需编译分段并支持取消。Web 固定 `externalPlugins: none`，并在服务端预留受控只读音乐源网关契约（`/api/v1/sources*`，默认空注册表）。

运行 `pnpm build:web`，把 `apps/web/dist` 及其 `assets` 目录部署在同一个 HTTP(S) 源下。产物使用相对 URL，支持子路径部署。验证记录见 [Web 端前后端架构拆分验收](../变更/验收/2026/12/Web端前后端架构拆分.md) 及早期[首条工作台链路](../变更/验收/2026/12/Web首条工作台链路.md)。

## 本机运行与 SQLite

1. 在仓库根目录运行 `pnpm build:web` 和 `pnpm start:web:local`。
2. 用浏览器打开 `http://127.0.0.1:8787/`，`/` 会直接跳转至 `/index.html`，挂载由本机 SQLite 驱动的完整 Classic 工作台。刷新页面或重启服务后，完整资料库、歌单、封面、播放历史与自定义配方均保持持久。旧路径 `/local-playlists.html` 会跳转至 `/index.html`。
3. 在启动终端按 `Ctrl+C` 优雅停止服务（会关闭读连接并执行 `PRAGMA wal_checkpoint(TRUNCATE)`）。再次使用同一数据库文件启动即可恢复资料库。

本机服务只监听 `127.0.0.1`，严格校验 `Host` 头，并接收同源浏览器请求（`Sec-Fetch-Site: same-origin`），映射为单一本机安装主体 `web-local` 并授予全量本地权限（`playlists:read`、`playlists:create`、`playlists:write`、`library:read`、`library:write`），无需外部账号。SQLite 默认位于操作系统用户数据目录的 `any-music/web/playlists.sqlite3`（Windows 为 `%LOCALAPPDATA%`），并持有同目录排他进程锁 `<db>.lock`。设置 `AM_WEB_DATABASE_FILE` 可指定 `apps/web/dist` 之外的持久化文件，设置 `AM_WEB_PORT` 可更换端口。[只读归属预检](Web宿主数据归属.md#只读迁移预检)。

两份产物构建完成后，也可直接为平台可执行文件传入 `--local apps/web/dist`。下文的 Bearer 模式供托管部署使用。

## 私有远程歌单

`crates/am-web-service` 是 Web 平台可独立部署的 Rust 后端，归根 Cargo workspace 管理。服务运行于多线程 Tokio、Axum 与 SQLite WAL（4 条只读连接池 + 单写者串行 `BEGIN IMMEDIATE`、`foreign_keys = ON`、`busy_timeout = 5s`、`<db>.lock` 排他进程锁与优雅停机 WAL checkpoint）。代码按 `config`、`auth`、`domain`、`repository`、`service`、`http`、`source_gateway` 分层，业务层通过 repository trait 与底层 SQLite 解耦。

服务内置前向版本迁移引擎（`schema_migrations` + `user_version = 3`，保留 `PRAGMA application_id = 0x414d5750`），支持 v1 → v2 → v3 无损升级：

- **健康探针**：`GET /api/v1/health` 返回 `{ status, mode, schemaVersion }`，不泄露隐私数据。
- **资料库与命名空间**：`GET /api/v1/library`（完整稳定快照，支持 `ETag`/`If-None-Match`）、`PUT/DELETE /api/v1/library/tracks/{track_id}`（曲目、喜欢与已发布自定义配方）、`POST /api/v1/library/import`（一次性本地导入，上限 8 MiB）、`PUT /api/v1/library/history/{track_id}`、`DELETE /api/v1/library/history`、`PATCH /api/v1/library/settings`，以及 `GET /api/v1/namespaces/{namespace}` 与 `GET/PUT/DELETE /api/v1/namespaces/{namespace}/{key}`。
- **歌单管理**：`GET/POST /api/v1/playlists`、`PUT /api/v1/playlists/order`、`GET/PATCH/DELETE /api/v1/playlists/{id}` 与 `PUT /api/v1/playlists/{id}/tracks`；由数据库级 `UNIQUE(owner_id, name_normalized)` 与复合租户外键保证唯一性和归属隔离，支持乐观并发（`expectedRevision`/`If-Match`），单条元数据请求上限 4 KiB，单用户最多 1,000 张歌单。
- **受控封面存储**：`POST /api/v1/covers`、`GET/DELETE /api/v1/covers/{cover_id}`（支持 `ETag`/`If-None-Match`）及 `POST /api/v1/covers/retain`。上传同时校验声明的 `Content-Type` 与文件魔数（仅 JPEG/PNG/WebP），落实单张 512 KiB、单用户 200 张与 8 MiB 总量预算，严格按用户隔离，并阻止删除仍被歌单引用的封面。
- **受控只读音乐源网关**：`GET /api/v1/sources`、`POST /api/v1/sources/{source_id}/search`、`POST /api/v1/sources/{source_id}/resolve` 预留服务端只读来源接口（默认 `SourceGatewayRegistry::empty()`）及并发/超时预算。

配置的签发者提供短期 RS256 访问 JWT，包含 `typ: at+jwt`、`iss`、`aud`、`sub`、`iat` 和 `exp`。服务校验固定公钥、精确签发者、专用受众、过期时间与十分钟最长令牌年龄。主体绑定将验证后的主体映射到服务内部用户 ID 与细粒度权限：`playlists:read`、`playlists:create`、`playlists:write`、`library:read`、`library:write`（其中 `library:read` 隐含歌单读，`library:write` 隐含歌单创建/写入）。令牌缺失或无效返回 `401`，未绑定或缺少权限返回 `403`。所有 API 响应统一携带 `Cache-Control: no-store`、`X-Content-Type-Options: nosniff`，`405` 返回与路由匹配的 `Allow` 头，错误使用结构化 `AppErrorState`。[JWT 校验选项](https://docs.rs/jsonwebtoken/12.0.0/jsonwebtoken/struct.Validation.html)。

在 `remote-service` 模式下，打开 `index.html`（或 `?connect=remote`）输入为该服务签发的访问令牌即可连接完整工作台。令牌与内存镜像不落 `localStorage`，断开时清除状态并取消在途请求。[用户及资源归属](Web宿主数据归属.md)。

### 后续 HTTPS 部署

1. 运行 `pnpm build:web-service` 构建 Rust 可执行文件。部署与服务器系统及架构对应的 `target/release/am-web-service`（Windows 后缀为 `.exe`），设置下表中的环境变量后启动。SQLite 数据库、锁文件和绑定文件放在站点公开目录之外的私有服务目录。
2. 将 `pnpm build:web` 产物作为静态文件部署在 HTTPS 源。把相同静态路径前缀下的 `api/v1/*` 转发到上游 `/api/v1/*`（例如 `/music/api/v1/*` → `/api/v1/*`），保留请求方法、`Authorization`、`Content-Type`、`If-None-Match`、`If-Match` 头和请求体。反代日志排除认证头和请求体。本机直连测试使用回环地址。
3. 启动前配置绑定。只有运营方明确配置相同内部用户 ID 的验证主体才会共享数据。撤销绑定或轮换公钥时，修改配置并重启服务。每个 SQLite 数据库文件保持单服务实例（`<db>.lock` 会阻止多进程同时写入）。

部署前先构建两份产物，确认 `PATH` 包含 OpenSSL，再从仓库根目录运行 `pnpm check:web:deployment`。检查使用临时回环 HTTPS 子路径 `/music/`、自动生成的身份与临时 SQLite 数据库，启动发布版可执行文件并验证静态资源、`/api/v1/health`、完整 v2/v3 资料库/歌单/封面/命名空间/音乐源接口、跨用户隔离、权限矩阵、服务停机 `502` 与静态 WAV 回退以及重启恢复。见[冒烟检查结果](../变更/验收/2026/12/Web部署冒烟检查.md)。

| 环境变量                      | 值                                                                                                                                                                                                                         |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AM_WEB_AUTH_ISSUER`          | 精确的 HTTPS 签发者，例如 `https://identity.example.test`                                                                                                                                                                  |
| `AM_WEB_AUTH_AUDIENCE`        | 专用受众，例如 `any-music-web`                                                                                                                                                                                             |
| `AM_WEB_AUTH_PUBLIC_KEY_FILE` | 身份提供者的 RSA 公钥，SPKI PEM 格式                                                                                                                                                                                       |
| `AM_WEB_BINDINGS_FILE`        | JSON 数组，条目示例为 `{"subject":"example-subject","localUserId":"local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee","permissions":["playlists:read","playlists:create","playlists:write","library:read","library:write"]}` |
| `AM_WEB_DATABASE_FILE`        | 服务私有持久化目录中的文件                                                                                                                                                                                                 |
| `AM_WEB_BIND`、`AM_WEB_PORT`  | 监听地址和端口，默认 `127.0.0.1:8787`                                                                                                                                                                                      |

完整 Classic 工作台会话需要 `library:read`（写入需要 `library:write`）。只操作歌单的窄权限客户端仍可仅授予 `playlists:read`、`playlists:create` 或 `playlists:write`。登录提供者与账号绑定由运营方管理。参见 [Web 端前后端架构拆分验收](../变更/验收/2026/12/Web端前后端架构拆分.md) 与[远程歌单验收记录](../变更/验收/2026/12/Web宿主与私有歌单.md)。
