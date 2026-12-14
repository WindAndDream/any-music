---
documentType: module-contract
runtimeScope: repository
---

# Web 工作台

[English](../../en/modules/web.md)

`apps/web` 挂载共享内嵌工作台和 Classic 完整主题，随应用发布两首可区分的两秒合成 WAV 曲目。在 Classic 打开**发现**，搜索**同源测试**，点击**查看歌曲**后播放。在**我的歌单**创建本地歌单，再从每首曲目的**操作**菜单加入歌单。打开歌单后，可以在**歌单信息**中改名，通过曲目封面调整顺序，或用**操作器**移除选中的曲目。[本地歌单编辑验收](../变更/验收/2026/12/WebClassic本地歌单编辑.md)。

Web 适配器将工作台的稳定值写入当前源的 `localStorage`，使用 `any-music:web:` 命名空间。同源刷新会恢复已保存的歌单。配额不足时，Classic 显示 `storage-write-failed`（`AM-5002`）。工作台在当前页面保留修改以便重试，刷新会读取最近一次成功保存的数据。

测试来源按需将每首曲目的稳定身份解析为构建内的媒体 URL，共享音频元素优先尝试原生播放。HTTP 回退端口仅允许对这两个资源发起 GET，支持有界读取和取消，并拒绝重定向。Web 使用 `externalPlugins: none`。测试来源随构建发布，无需账号。

运行 `pnpm build:web`，把 `apps/web/dist` 及其 `assets` 目录部署在同一个 HTTP(S) 源下。产物使用相对 URL，支持子路径部署。验证结果见[变更记录](../变更/验收/2026/12/Web首条工作台链路.md)。

## 本机运行与 SQLite

1. 在仓库根目录运行 `pnpm build:web` 和 `pnpm start:web:local`。
2. 用浏览器打开 `http://127.0.0.1:8787/`，会直接进入 SQLite 歌单页。点击**创建歌单**保存名称和可选简介，刷新页面或重启服务后仍可读取。点击**打开本地工作台**进入 Classic 播放。
3. 在启动终端按 `Ctrl+C` 停止服务。再次启动时使用同一个数据库文件即可读取已保存的歌单。

本机服务只监听 `127.0.0.1`，提供已构建的页面，并接收浏览器的同源歌单请求。本机安装对应一个可读写的用户，无需外部账号。SQLite 默认放在操作系统的用户数据目录下，文件为 `any-music/web/playlists.sqlite3`。Windows 的用户数据目录为 `%LOCALAPPDATA%`。设置 `AM_WEB_DATABASE_FILE` 可指定 `apps/web/dist` 之外的持久化文件，设置 `AM_WEB_PORT` 可更换端口。SQLite 保存歌单名称、简介和 ID。Classic 可播放资料库继续使用浏览器的 `localStorage`，也可由静态构建独立提供。[只读归属预检](Web宿主数据归属.md#只读迁移预检)。

两份产物构建完成后，也可直接为平台可执行文件传入 `--local apps/web/dist`。下文的 Bearer 模式供后续部署使用。

## 私有远程歌单

`crates/am-web-service` 是 Web 平台可独立部署的 Rust 后端，采用 Axum 和 SQLite，归根 Cargo workspace 管理。`GET /api/v1/playlists` 返回用户的私有歌单摘要与 `canCreate`。`POST /api/v1/playlists` 接收 `name` 和可选的 `description`，规范化 Unicode 和空白，执行大小写无关的重名校验，返回已提交的歌单。读写按解析后的用户作用域执行。请求 JSON 上限为 4 KiB，每个用户最多可创建 1,000 张歌单。SQLite 沿用现有版本 1 的结构，持久化稳定 ID、名称、简介和创建时间。

配置的签发者提供短期 RS256 访问 JWT，包含 `typ: at+jwt`、`iss`、`aud`、`sub`、`iat` 和 `exp`。服务校验固定公钥、精确签发者、专用受众、过期时间与十分钟最长令牌年龄。配置的主体绑定决定服务内部的用户及权限。令牌缺失或无效返回 401，未绑定或缺少操作权限返回 403。响应设置 `Cache-Control: no-store`，错误使用结构化的 `AppErrorState`。[JWT 校验选项](https://docs.rs/jsonwebtoken/12.0.0/jsonwebtoken/struct.Validation.html)。

在 `remote.html` 打开远程歌单页，输入为该服务签发的访问令牌即可读取歌单，具备权限时可以创建。令牌和结果只放在页面内存，断开连接时清除并取消请求。独立 Classic 入口继续使用浏览器资料库。[用户及资源归属](Web宿主数据归属.md)。

### 后续 HTTPS 部署

1. 运行 `pnpm build:web-service` 构建 Rust 可执行文件。部署与服务器系统及架构对应的 `target/release/am-web-service`（Windows 后缀为 `.exe`），设置下表中的环境变量后启动。SQLite 数据库和绑定文件放在站点公开目录之外的私有服务目录。
2. 将 `pnpm build:web` 产物作为静态文件部署在 HTTPS 源。把相同静态路径前缀下的 `api/v1/playlists` 转发到上游 `/api/v1/playlists`，保留请求方法、Bearer 头和请求体。例如 `/music/remote.html` 会访问 `/music/api/v1/playlists`。反代日志排除认证头和请求体。本机直连测试使用回环地址。
3. 启动前配置绑定。只有运营方明确配置相同内部用户 ID 的验证主体才会共享数据。撤销绑定或轮换公钥时，修改配置并重启服务。本批使用单服务实例和持久化数据库。

部署前先构建两份产物，确认 `PATH` 包含 OpenSSL，再从仓库根目录运行 `pnpm check:web:deployment`。检查使用临时回环 HTTPS 站点、自动生成的身份和临时 SQLite 数据库，启动并验证发布版可执行文件。见[冒烟检查结果](../变更/验收/2026/12/Web部署冒烟检查.md)。

| 环境变量                      | 值                                                                                                                                                                        |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AM_WEB_AUTH_ISSUER`          | 精确的 HTTPS 签发者，例如 `https://identity.example.test`                                                                                                                 |
| `AM_WEB_AUTH_AUDIENCE`        | 专用受众，例如 `any-music-web`                                                                                                                                            |
| `AM_WEB_AUTH_PUBLIC_KEY_FILE` | 身份提供者的 RSA 公钥，SPKI PEM 格式                                                                                                                                      |
| `AM_WEB_BINDINGS_FILE`        | JSON 数组，条目示例为 `{"subject":"example-subject","localUserId":"local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee","permissions":["playlists:read","playlists:create"]}` |
| `AM_WEB_DATABASE_FILE`        | 服务私有持久化目录中的文件                                                                                                                                                |
| `AM_WEB_BIND`、`AM_WEB_PORT`  | 监听地址和端口，默认 `127.0.0.1:8787`                                                                                                                                     |

远程页面连接需要 `playlists:read`。仅持有 `playlists:create` 的 API 客户端可创建歌单。此批由运营方接入登录提供者并配置绑定。参见[远程歌单验收记录](../变更/验收/2026/12/Web宿主与私有歌单.md)。
