---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web HTTPS 部署冒烟检查

[English](../../../../../en/changes/acceptance/2026/12/web-https-smoke.md)

## 自动化结果

独立 Web 发布产物通过了同一回环 HTTPS 站点下 `/music/` 子路径的自动化检查。检查使用静态构建产物、Rust 发布可执行文件与两个合成身份。

- 两个 HTML 入口及其 JavaScript 和 CSS 均在指定子路径返回 `200`。停服时 API 返回 `502`，Classic 入口和打包的 WAV 仍返回 `200`，WAV 与源码样本逐字节一致。
- 两个用户均能创建私有歌单（`201`），读取时各自只看到自己的数据（`200`）。过期令牌返回 `401`，并带有 Bearer 认证质询，新令牌返回 `200`。使用同一 SQLite 文件重启发布可执行文件后，两人均能读取各自的歌单。

2026-12-02 在 Windows x64 上，以 `e52fb1b` 为基线并包含部署冒烟脚本的工作区通过复验。`pnpm build:web` 生成 `apps/web/dist`，`pnpm build:web-service` 生成 `target/release/am-web-service.exe`。两项构建均通过。Vite 对 2.50 MB 的 Classic 入口产物发出了体积警告。

`pnpm check:web:deployment` 通过（1 项），使用 Node.js 24.11.1、pnpm 10.23.0、Git for Windows 提供的 OpenSSL 3.5.7 和 Rust 1.91.1 构建的发布版服务。`pnpm --filter @any-music/web test`（7 项）、`pnpm --filter @any-music/web typecheck` 及 `cargo test -p am-web-service --locked`（3 项）也通过。

真实 HTTPS 浏览器场景见[后续公网部署验收计划](../../../../计划/未来/WebHTTPS部署Chrome验收.md)。
