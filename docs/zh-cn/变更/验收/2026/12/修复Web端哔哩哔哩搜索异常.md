---
documentType: change-acceptance
runtimeScope: shared
status: awaiting-acceptance
---

# 修复 Web 端哔哩哔哩搜索空结果与 NaN 页数

[English](../../../../en/changes/acceptance/2026/12/fix-web-bilibili-search.md)

## 目标与实现范围

修复 Web 端发现板块使用哔哩哔哩搜索时显示 `0 首已加载`、`NaN 页内容` 且无歌曲的问题，并排查其他平台搜索是否存在同类问题。

- **独立 Rust 后端（`crates/am-web-service/src/service/account_service.rs`、`crates/am-web-service/src/http/static_files.rs`）**：
  - 在哔哩哔哩扫码登录校验阶段以及代理 B 站 HTTP 请求前，通过 `GET /x/frontend/finger/spi`（携带 `Referer: https://www.bilibili.com/`）为缺失 `buvid3` 的账号补齐并持久化 `buvid3` / `buvid4` Cookie，兼容已有账号无需重新登录。
  - 在 `proxy_http`（调用方未传 `Referer` 时）和 `probe_bilibili_identity` 中默认附加 `Referer: https://www.bilibili.com/`。
  - 在本地静态路由中对 `/` 与 `/index.html` 返回 `Cache-Control: no-store`，避免浏览器缓存旧版前端入口。
  - 在 `am-web-service` 本地 CORS 与 `X-Any-Music-Client: tauri` 鉴权中补充放行 Tauri 开发源（`http://127.0.0.1:21420`、`http://localhost:21420`），避免 `pnpm dev:tauri` 连接本机后端失败后静默回退到离线模式。
- **Tauri 原生 HTTP（`apps/tauri/src-tauri/src/network/http.rs`）**：
  - 在离线／独立桌面端与移动端路径中同样通过 `send_routed`（保留账号代理与取消语义）请求 `GET https://api.bilibili.com/x/frontend/finger/spi` 补齐并持久化 `buvid3`/`buvid4`，并对缺失 `Referer` 的 B 站请求默认附带 `Referer: https://www.bilibili.com/`。
- **哔哩哔哩音乐源适配器（`packages/plugin-source-bilibili/src/bilibili-api.ts`、`packages/plugin-source-bilibili/src/bilibili-plugin.ts`）**：
  - 为 `BilibiliApi` 请求统一携带 `Referer: https://www.bilibili.com/`（B 站 `/x/web-interface/wbi/search/type` 缺少 `buvid3` 或 `Referer` 任一项都会返回 `code: 0, data: { v_voucher }`）。
  - 将 `data.v_voucher` 风控响应识别为 `MusicSourceError('rate-limited')`，并将非对象 `data` 拒绝为 `invalid-response`。
  - 对 B 站搜索与合集／投稿等列表的分页字段（`page`、`pagesize`、`numResults`、`result` 数组类型等）做整数与结构校验，避免缺字段静默产出 `pageNumber: undefined`。
- **共享目录分页管线（`packages/music-workbench/src/features/music-sources/use-track-catalog.ts`）**：
  - 校验消费到的 `page.pageNumber` 必须为正安全整数，否则抛出 `AppError('invalid-response')`，防止任意来源将 `loadedPageCount` 污染为 `NaN`。
- **其他平台搜索排查结论**：
  - **网易云音乐（`packages/plugin-source-netease`）**：`NeteaseApi` 已发送 `Referer`/`Origin`，`am-web-service` 扫码登录已写入访客 Cookie，`NeteaseMusicSourcePlugin.search()` 使用本地正整数 `page` 计数并严格校验 `songCount` 与 `songs[]`，不会出现该问题。
  - **抖音（`packages/plugin-source-douyin`）**：仅 Tauri 桌面端启用；使用本地整数 `pageNumber` 并严格校验 `data[]`、`verify_check` 与终止状态，不会出现 `NaN 页内容`。
  - **外置原生目录插件（`native-catalog-source.ts`）**：仅桌面端启用（Web 端固定 `externalPlugins: 'none'`）；严格校验 `page.pageNumber === pageNumber`，不会出现 `NaN 页内容`。

## 自动化验证证据

- `pnpm --filter @any-music/plugin-source-bilibili test`：6 个测试文件、81 项通过（含 `Referer`、`v_voucher` → `rate-limited`、缺失分页字段 → `invalid-response` 回归测试）。
- `pnpm --filter @any-music/music-workbench test`：71 个测试文件、613 项通过（含异常 `pageNumber` 防护，确保 `loadedPageCount === 0`）。
- `pnpm --filter @any-music/service-client test`：1 个测试文件、2 项通过。
- `pnpm --filter @any-music/web test`：1 个测试文件、1 项通过。
- `cargo test -p am-web-service --locked`：25 项通过（含 `bilibili_proxy_bootstraps_and_persists_buvid_cookies_for_search`）。
- `pnpm format:check`、`pnpm lint`、受影响包 `typecheck`（`plugin-source-bilibili`、`music-workbench`、`service-client`、`web`）、`cargo fmt --check`、`cargo clippy -p am-web-service --all-targets --locked -- -D warnings`、`pnpm build:web`、`pnpm build:web-service`：全部通过。
- 独立临时库端到端验证（`target/release/am-web-service.exe`）：已确认 `/index.html` 返回 `Cache-Control: no-store`，B 站搜索第 1/2 页（不传 `Referer` 时仍返回 `page: 1/2`、`items: 30`、`v_voucher: false`）、重启后持久化 `buvid3`/`buvid4` 复用搜索（`page: 1`、`items: 30`、`v_voucher: false`）以及网易云搜索（`songCount: 276`、`items: 30`）均正常。

## 待完成实机验收

- 运行 `pnpm start:web:local` 后在 Web 端发现板块分别使用已登录的哔哩哔哩与网易云账号搜索，确认真实歌曲列表、页数与播放正常。

下一步：按用户要求在 Web 端进行发现页实机搜索验收。
