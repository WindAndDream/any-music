---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web 产品存储隔离

[English](../../../../../en/changes/acceptance/2026/12/web-product-storage-isolation.md)

2026-12-03 在基于 `e52fb1b` 的工作区验证，环境为 Windows x64、Node.js 24.11.1、pnpm 10.23.0 和 Rust 1.91.1。本轮范围为 Web 合成数据写入与恢复，以及 Tauri 桌面端和 Tampermonkey 存储适配器检查。正常启动和本轮验证的歌单操作中未发现跨端读写。本次补充验证并记录现有存储契约。[各端存储归属](../../../../板块/Web宿主数据归属.md#各端产品存储)。

## Web Classic

DOM 夹具挂载正式工作台，创建歌单、改名，随即在同一个浏览器存储中重新挂载。Classic 恢复同一歌单 ID 和新名称。读写均使用 Web 前缀，模拟桌面、管理器和无前缀的条目保持原始字节，流程没有发送 API 请求。启动使用注入的浏览器存储。可移植歌单导入由用户选择文件触发。

## Web SQLite

本机歌单页通过同源 API 列出和创建摘要，期间没有访问浏览器存储。Rust 集成测试用同一个 SQLite 文件重建回环路由和存储。另一项自动 HTTP 检查通过 `--local apps/web/dist` 和临时 `AM_WEB_DATABASE_FILE` 在回环端口启动调试版服务。两个构建入口均返回 `200`，创建返回 `201`。第二个进程打开同一数据库后返回 `200`，恢复的摘要完全一致，包括 ID、简介和创建时间。相邻的合成 `product.json` 保持原始字节。SQLite 入口目前提供摘要列表和创建，Classic 编辑使用自己的浏览器资料库。

## Tauri 桌面端与 Tampermonkey

两个适配器向同一资料库仓库提供 `StableValueStorage`。Tauri 使用 WebView 和原生快照镜像，Tampermonkey 使用脚本管理器的 GM 代际存储。适配器测试模拟 IPC 或 GM，覆盖各自边界内的读取、提交和恢复。

## 命令与结果

| 命令                                                                                                                                        | 结果                                                                               |
| ------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `pnpm --filter @any-music/web test`                                                                                                         | jsdom 和 Node 下的 22 项测试通过。                                                 |
| `cargo test -p am-web-service --locked`                                                                                                     | 8 项集成测试通过，覆盖回环重启、数据库归属及只读预检。                             |
| 向 `node --input-type=module` 传入 HTTP 合成夹具，两次运行 `target/debug/am-web-service.exe --local apps/web/dist`                          | 独立进程重启检查通过。                                                             |
| `pnpm --filter @any-music/music-workbench test local-music-library-repository use-local-music-library storage-repository-keys`              | 30 项共享资料库和存储契约测试通过。                                                |
| `pnpm --filter @any-music/tauri exec vitest run test/platform/product-storage.test.ts`                                                      | 14 项适配器测试通过。                                                              |
| `pnpm --filter @any-music/userscript exec vitest run --config vitest.config.ts test/platform/product-storage.test.ts`                       | 17 项适配器测试通过。                                                              |
| `pnpm --filter @any-music/web typecheck`、`pnpm --filter @any-music/music-workbench typecheck`                                              | 均通过。                                                                           |
| `pnpm build:web`、`pnpm build:web-service`                                                                                                  | 均通过。Vite 报告 Classic 入口文件压缩前的最小化体积为 2,504.43 kB，超过建议阈值。 |
| `node scripts/check-package-boundaries.mjs`、`pnpm exec oxlint apps/web/test/workbench-flow.test.ts apps/web/test/remote-playlists.test.ts` | 均通过。                                                                           |
| `pnpm check:privacy`、针对改动文件的 `pnpm exec oxfmt --check`、`git diff --check`                                                          | 工作区隐私扫描、改动文件格式及差异空白检查均通过。                                 |

本轮验收限于合成夹具和代码路径。真实浏览器刷新、已安装的 Tauri 与 Tampermonkey 运行行为及真实产品数据超出本轮范围。完整仓库提交门禁留待授权提交时执行。
