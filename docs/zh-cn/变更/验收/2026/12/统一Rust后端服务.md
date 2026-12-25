---
documentType: change-acceptance
runtimeScope: repository
status: awaiting-acceptance
---

# 统一 Web、篡改猴与桌面端至独立 Rust 后端服务

[English](../../../../en/changes/acceptance/2026/12/unified-rust-backend.md)

## 目标与已交付范围

将 **Web**、**篡改猴（Userscript）** 与 **桌面端（Tauri）** 的资料库、歌单、标签、播放历史、封面以及非抖音音乐平台账号／请求／媒体流（`bilibili`、`netease`）统一收敛到独立 Rust 后端（`crates/am-web-service`），默认本地运行（`http://127.0.0.1:8787`）并支持后续公网 HTTPS 部署；桌面端仅**抖音**平台保留原生 WebView2 实现，并清理冗余与过时文件。

- **独立 Rust 后端（`crates/am-web-service`）**：
  - Schema v4（`0004_source_accounts_v4.sql`）新增按 `owner_id` 隔离的 `source_accounts` 与 `source_account_credentials`，通过 ChaCha20-Poly1305（`crypto.rs`，主密钥来自 `AM_WEB_CREDENTIAL_KEY_FILE` 或 `<db_dir>/credential.key`）加密持久化 `reqwest_cookie_store::CookieStore` JSON。
  - 新增 `/api/v1/accounts*`（账号管理、B 站／网易云纯 HTTP 扫码登录、状态校验、白名单账号上游 HTTP 代理）与 `/api/v1/media/grants*` + `/api/v1/media/{grant_id}`（短时效不透明句柄 Range/206 媒体流代理，停用或删除账号时立即吊销）。
  - 本机模式支持三端鉴权与跨域（Web 同源 `Sec-Fetch-Site: same-origin`、篡改猴 `GM_xmlhttpRequest` `X-Any-Music-Client: userscript`、Tauri `X-Any-Music-Client: tauri` + `tauri.localhost` CORS）；公网模式支持 RS256 Bearer JWT 与可选 `AM_WEB_CORS_ORIGINS`。
  - 清理过时的空占位模块 `source_gateway.rs`、`http/sources.rs` 及 `remote.html`/`local-playlists.html` 静态路由。
- **共享客户端包（`packages/service-client`）**：
  - 封装纯 TS 传输层、REST 客户端、服务端存储桥接、封面缓存、会话管理、账号运行时、Range 媒体 HTTP 与音乐源构造器（`@any-music/service-client`），以及共享 Vue 连接、账号管理、账号切换与扫码登录组件（`@any-music/service-client/vue`）。
  - 已在 `scripts/check-package-boundaries.mjs` 与 `scripts/test/helpers/package-workspace.mjs` 登记边界。
- **Web 端（`apps/web`）**：
  - 迁移至 `@any-music/service-client`，提供 B 站与网易云桌面同款平台选择／账号切换及 `@any-music/plugin-tag-management`。
  - 清理过时的 `web-test` 合成音频夹具、`server-source-gateway.ts`、重复 API／桥接文件与 `remote.html` 历史跳转入口。
- **篡改猴端（`apps/userscript`）**：
  - 通过 `gm-service-transport.ts`（`GM_xmlhttpRequest` 携带 `X-Any-Music-Client: userscript`）连接本地或公网 HTTPS Rust 后端，绕过宿主页面 CORS 与混合内容限制。
  - 更新 `vite.config.ts` 中 `@connect`（`127.0.0.1`、`localhost`、`*`）并精简 `@grant` 为存储与 `GM_xmlhttpRequest`。
  - 清理过时的直连 GM 抖音页面桥接／捕获／签名器、直连 GM 代理与多标签页 GM 资料库存储。
- **桌面端（`apps/tauri`）**：
  - 后端可达时将资料库、歌单、标签、封面及 B 站／网易云账号与播放接入 `tauriBackendSession`（不可达时自动回退原生本地模式），同时仅抖音保留原生 WebView2 及原生下载目录／保存能力。
  - 更新 `apps/tauri/src-tauri/tauri.conf.json` 的 CSP（`media-src` 与 `connect-src`），放行 `http://localhost:*` 与 `https:`。

## 自动化验证证据

- `pnpm format && pnpm lint`：通过（0 错误；包边界、插件隔离、插件 VM、移动端边界与 `oxlint` 全通过）。
- `pnpm typecheck`：全部 24 个工作区包与 Rust `check:rust`（`check:protocol:generated`、`check:rust:boundaries`、`cargo fmt --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`）全通过。
- `pnpm test`：通过全部 `scripts/test/*.test.mjs`、全部共享包（含 `@any-music/service-client` 与 `@any-music/plugin-source-netease`）、`apps/tauri`（53 个 TS 测试文件、204 个 Rust 单元测试、24 个 `am-web-service` 集成测试、200 条协议差分用例）、`apps/userscript`（8 个测试文件 32 条测试）与 `apps/web`。
- `pnpm build:web && pnpm build:web-service && pnpm check:web:deployment`：通过（发布版 `am-web-service` 在回环 HTTPS 子路径 `/music/` 下验证 Schema v4 健康检查、账号、资料库／歌单／封面、跨租户隔离、停机 `502` 与重启恢复）。
- `pnpm build:userscript` 与 `pnpm --filter @any-music/tauri build:frontend`：通过（含 `userscriptBundleBoundary` 与 `themeBundleAudit`）。
- `pnpm check:rust:deny`（`advisories ok, bans ok, licenses ok, sources ok`）与 `pnpm check:rust:msrv`（Rust `1.90.0`）：通过。
- `pnpm check:privacy && pnpm check:privacy:history`：通过（2,478 个工作区文件及历史扫描均 0 告警）。

## 待人工实机验收项

- 在本机启动 `pnpm start:web:local`（`http://127.0.0.1:8787`）以及后续公网 HTTPS 部署环境中完成以下实机验证：
  1. **Web 端（`apps/web`）**：B 站与网易云扫码登录、平台切换、搜索／导入／Range 播放，以及刷新和服务重启后的歌单／标签／封面持久化。
  2. **已安装篡改猴（`apps/userscript/dist/any-music.user.js`）**：在任意网页通过 **设置 → 服务端连接** 连接本机 `http://127.0.0.1:8787` 与公网 HTTPS 后端（确认 `@connect` 放行与绕过宿主 CORS／混合内容），验证与 Web／桌面端共享资料库与账号。
  3. **Tauri 桌面端（`apps/tauri`）**：验证 B 站／网易云及资料库／歌单／标签通过统一后端实时共享，同时抖音原生 WebView2 搜索与登录保持正常。

下一步：待用户发起实机验收时，在本地与公网环境验证三端联调。
