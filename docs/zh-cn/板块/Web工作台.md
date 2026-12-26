---
documentType: module-contract
runtimeScope: repository
---

# Web 工作台与统一 Rust 后端

[English](../../en/modules/web.md)

`apps/web` 通过单一主入口（`index.html`）挂载共享内嵌工作台和 Classic 完整主题（`@any-music/music-workbench`、`@any-music/ui`、`@any-music/theme-default`、`@any-music/plugin-tag-management`），并经由 `@any-music/service-client` 连接独立 Rust 后端（`crates/am-web-service`）。

启动时由 `bootstrapWebWorkbench` 通过 `BackendSessionStore` 探测 `GET ./api/v1/health`（或用户配置的后端地址）：

- **本机服务（`am-web-service --local`）**：挂载前从 SQLite 拉取权威资料库、歌单、标签、播放历史、封面以及哔哩哔哩／网易云音乐账号；后续变更经 `ServerStorageBridge` 与 `ServerPlaylistCoverCache` 串行落盘。
- **远端 HTTPS 服务**：通过外部签发的 RS256 Bearer JWT 鉴权。令牌与内存镜像仅驻留内存，连接后拉取服务端权威资料库与账号，断开时清空状态并中止在途请求。
- **离线回退**：未连接后端时，Classic 仍可挂载空内存工作台，并引导用户在**设置 → 服务端连接**中配置后端地址或令牌。

服务端数据库是唯一权威数据源，不做长期 `localStorage` ↔ 服务端双向同步。当浏览器存在历史 `any-music:web:local-library:v1` 数据时，连接面板提供显式一次性导入（`POST /api/v1/library/import`）。

Web 端通过 `@any-music/service-client`（`createBackendMusicSources`、`BackendAccountRuntime`、`BackendAccountSettingsPanel`、`BackendAccountSettingsOverlay`、`BackendAccountSwitchDialog`）提供与桌面端一致的平台选择（**哔哩哔哩**、**网易云音乐**）、多账号扫码登录与账号切换能力。Web 固定 `externalPlugins: none`，不将媒体字节、Cookie 或临时链接写入产品快照。

运行 `pnpm build:web`，把 `apps/web/dist` 及其 `assets` 目录部署在同一个 HTTP(S) 源下。产物使用相对 URL，支持子路径部署。验证记录见[统一 Rust 后端验收](../变更/验收/2026/12/统一Rust后端服务.md)与早期 [Web 端前后端架构拆分验收](../变更/验收/2026/12/Web端前后端架构拆分.md)。

## 本机运行与 SQLite

1. 在仓库根目录运行 `pnpm build:web` 和 `pnpm start:web:local`。
2. 用浏览器打开终端打印的地址（默认 `http://127.0.0.1:8787/`）。若未显式设置 `AM_WEB_PORT` 且 `8787` 被占用，`am-web-service` 会自动在 `8787..=8806` 范围内顺延尝试可用端口（全部被占时回退至系统分配的空闲端口），并同步以实际绑定端口做 `Host` 校验。`/` 直接跳转至 `/index.html`，挂载由本机 SQLite 驱动的完整 Classic 工作台。篡改猴端（`apps/userscript`）与桌面端（`apps/tauri`）默认连接 `http://127.0.0.1:8787`，在 `8787` 不可用时也会自动顺延探测 `8787..=8806` 上的 `local-service`，三端共享同一份资料库、歌单、标签、封面与 B 站／网易云账号。
3. 在启动终端按 `Ctrl+C` 优雅停止服务（关闭读连接并执行 `PRAGMA wal_checkpoint(TRUNCATE)`）。再次使用同一数据库文件启动即可恢复全部数据。

本机服务只监听 `127.0.0.1`，严格校验 `Host` 头（`127.0.0.1:<port>` 或 `localhost:<port>`），并接收以下三类客户端请求：

- 同源浏览器请求（`Sec-Fetch-Site: same-origin`）
- 篡改猴 `GM_xmlhttpRequest` 请求（携带 `X-Any-Music-Client: userscript`，无跨站浏览器 `Origin`）
- Tauri 桌面端请求（携带 `X-Any-Music-Client: tauri`，支持回环 `tauri.localhost` CORS）

本机请求映射为单一安装主体 `web-local` 并授予全量本地权限（`playlists:read`、`playlists:create`、`playlists:write`、`library:read`、`library:write`）。SQLite 默认位于操作系统用户数据目录的 `any-music/web/playlists.sqlite3`（Windows 为 `%LOCALAPPDATA%`），同目录保存 ChaCha20-Poly1305 凭证主密钥 `credential.key` 及排他进程锁 `<db>.lock`。可通过 `AM_WEB_DATABASE_FILE`、`AM_WEB_CREDENTIAL_KEY_FILE` 与 `AM_WEB_PORT` 自定义路径与端口。[只读归属预检](Web宿主数据归属.md#只读迁移预检)。

## 独立 Rust 后端（`crates/am-web-service`）

`crates/am-web-service` 是归根 Cargo workspace 管理、供 Web、篡改猴与 Tauri 共同复用的独立 Rust 后端。服务运行于多线程 Tokio、Axum 与 SQLite WAL（4 条只读连接池 + 单写者串行 `BEGIN IMMEDIATE`、`foreign_keys = ON`、`busy_timeout = 5s`、`<db>.lock` 排他进程锁与优雅停机 WAL checkpoint），按 `config`、`auth`、`crypto`、`domain`、`repository`、`service`、`http` 分层。

服务内置前向版本迁移引擎（`schema_migrations` + `user_version = 4`，保留 `PRAGMA application_id = 0x414d5750`），支持 v1 → v2 → v3 → v4 无损升级：

- **健康探针**：`GET /api/v1/health` 返回 `{ status, mode, schemaVersion }`，不泄露隐私数据。
- **资料库与命名空间**：`GET /api/v1/library`（完整稳定快照，支持 `ETag`/`If-None-Match`）、`PUT/DELETE /api/v1/library/tracks/{track_id}`（曲目、喜欢与已发布自定义配方）、`POST /api/v1/library/import`（一次性本地导入，上限 8 MiB）、`PUT /api/v1/library/history/{track_id}`、`DELETE /api/v1/library/history`、`PATCH /api/v1/library/settings`，以及 `GET /api/v1/namespaces/{namespace}` 与 `GET/PUT/DELETE /api/v1/namespaces/{namespace}/{key}`（涵盖 `workbench` 设置与标签命名空间）。
- **歌单管理**：`GET/POST /api/v1/playlists`、`PUT /api/v1/playlists/order`、`GET/PATCH/DELETE /api/v1/playlists/{id}` 与 `PUT /api/v1/playlists/{id}/tracks`；由数据库级 `UNIQUE(owner_id, name_normalized)` 与复合租户外键保证唯一性和归属隔离，支持乐观并发（`expectedRevision`/`If-Match`），单条元数据请求上限 4 KiB，单用户最多 1,000 张歌单。
- **受控封面存储**：`POST /api/v1/covers`、`GET/DELETE /api/v1/covers/{cover_id}`（支持 `ETag`/`If-None-Match`）及 `POST /api/v1/covers/retain`。上传同时校验声明的 `Content-Type` 与文件魔数（仅 JPEG/PNG/WebP），落实单张 512 KiB、单用户 200 张与 8 MiB 总量预算，严格按用户隔离，并阻止删除仍被歌单引用的封面。
- **音乐源账号、扫码登录与加密 CookieStore（Schema v4）**：`GET/POST /api/v1/accounts`、`PATCH/DELETE /api/v1/accounts/{account_id}`、`POST /api/v1/accounts/{account_id}/check`、`POST /api/v1/accounts/{account_id}/qr/{start,poll,cancel}` 与 `POST /api/v1/accounts/{account_id}/http`。内置哔哩哔哩与网易云音乐纯 HTTP 扫码登录；每个账号的 `reqwest_cookie_store::CookieStore` JSON 经 ChaCha20-Poly1305 加密后存入 `source_account_credentials`（严格按 `owner_id` 隔离），严格限制上游域名白名单、拒绝调用方透传凭证请求头，并在请求后自动持久化刷新的 Cookie。
- **不透明句柄 Range 媒体流代理**：`POST /api/v1/media/grants`、`DELETE /api/v1/media/grants/{grant_id}` 与 `GET /api/v1/media/{grant_id}`。为白名单 B 站／网易云媒体地址签发短时效不透明句柄，自动携带账号 Cookie 与必需 `Referer`，支持 `Range` / `206 Partial Content` 分段流播放，并在账号停用或删除时立即撤销全部活跃句柄。

远端模式下，配置的签发者提供短期 RS256 访问 JWT（`typ: at+jwt`、`iss`、`aud`、`sub`、`iat`、`exp`）。服务校验固定公钥、精确签发者、专用受众、过期时间与十分钟最长令牌年龄。主体绑定映射到内部用户 ID 与细粒度权限：`playlists:read`、`playlists:create`、`playlists:write`、`library:read`、`library:write`。令牌缺失或无效返回 `401`，未绑定或缺少权限返回 `403`。所有 API 响应统一携带 `Cache-Control: no-store`、`X-Content-Type-Options: nosniff`，`405` 返回与路由匹配的 `Allow` 头，错误使用结构化 `AppErrorState`。[JWT 校验选项](https://docs.rs/jsonwebtoken/12.0.0/jsonwebtoken/struct.Validation.html)。

### 后续公网 HTTPS 部署

1. 运行 `pnpm build:web-service` 构建 Rust 可执行文件。部署与服务器系统及架构对应的 `target/release/am-web-service`（Windows 后缀为 `.exe`），设置下表环境变量后启动。SQLite 数据库、锁文件、凭证主密钥与绑定文件须放在公开目录之外的私有服务目录。
2. 将 `pnpm build:web` 产物作为静态文件部署在 HTTPS 源，并把相同静态前缀下的 `api/v1/*` 转发到上游 `/api/v1/*`（例如 `/music/api/v1/*` → `/api/v1/*`），保留请求方法、`Authorization`、`Content-Type`、`Range`、`If-None-Match`、`If-Match` 头和请求体，且反代日志不得记录认证头和请求体。
3. 如需桌面端或跨域浏览器连接公网服务，设置 `AM_WEB_CORS_ORIGINS`（逗号分隔的允许 Origin 列表）。篡改猴端通过 `GM_xmlhttpRequest` 直接访问公网 HTTPS 接口（在**设置 → 服务端连接**填写公网服务地址与 Bearer 令牌）。
4. 启动前配置主体绑定，且每个 SQLite 数据库文件保持单服务实例（`<db>.lock` 会阻止多进程同时写入）。

部署前先构建两份产物，确认 `PATH` 包含 OpenSSL，再从仓库根目录运行 `pnpm check:web:deployment`。检查使用临时回环 HTTPS 子路径 `/music/`、自动生成的身份与临时 SQLite 数据库，启动发布版可执行文件并验证静态资源、`/api/v1/health`（`schemaVersion: 4`）、资料库／歌单／封面／命名空间／账号接口、跨用户隔离、权限矩阵、服务停机 `502` 以及重启恢复。见[冒烟检查结果](../变更/验收/2026/12/Web部署冒烟检查.md)。

| 环境变量                      | 值                                                                                                                                                                                                                         |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AM_WEB_AUTH_ISSUER`          | 精确的 HTTPS 签发者，例如 `https://identity.example.test`                                                                                                                                                                  |
| `AM_WEB_AUTH_AUDIENCE`        | 专用受众，例如 `any-music-web`                                                                                                                                                                                             |
| `AM_WEB_AUTH_PUBLIC_KEY_FILE` | 身份提供者的 RSA 公钥，SPKI PEM 格式                                                                                                                                                                                       |
| `AM_WEB_BINDINGS_FILE`        | JSON 数组，条目示例为 `{"subject":"example-subject","localUserId":"local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee","permissions":["playlists:read","playlists:create","playlists:write","library:read","library:write"]}` |
| `AM_WEB_DATABASE_FILE`        | 服务私有持久化目录中的文件                                                                                                                                                                                                 |
| `AM_WEB_CREDENTIAL_KEY_FILE`  | 可选，32 字节 ChaCha20-Poly1305 凭证主密钥文件路径（默认 `<db_dir>/credential.key`）                                                                                                                                       |
| `AM_WEB_CORS_ORIGINS`         | 可选，逗号分隔的跨域来源白名单（供 Tauri 桌面端等跨域客户端连接公网后端）                                                                                                                                                  |
| `AM_WEB_BIND`、`AM_WEB_PORT`  | 监听地址和端口，默认 `127.0.0.1:8787`（未设置 `AM_WEB_PORT` 时若端口被占用会自动顺延尝试 `8787..=8806`，全占用时回退至系统分配端口；显式设为 `0` 直接由系统分配动态端口，设为非零端口则严格绑定）                          |

完整 Classic 工作台会话需要 `library:read`（写入与账号管理需要 `library:write`）。只操作歌单的窄权限客户端仍可仅授予 `playlists:read`、`playlists:create` 或 `playlists:write`。参见[统一 Rust 后端验收](../变更/验收/2026/12/统一Rust后端服务.md)与 [Web 端前后端架构拆分验收](../变更/验收/2026/12/Web端前后端架构拆分.md)。
