---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web 首条工作台链路

[English](../../../../../en/changes/acceptance/2026/12/web-first-workbench-flow.md)

[Web 入口](../../../../板块/Web工作台.md)复用共享工作台和 Classic，绑定按源隔离的 `localStorage` 和一首随构建发布的合成测试曲目。此次范围覆盖播放、加入歌单、刷新后恢复和存储写入失败。

- `pnpm --filter @any-music/web test` 通过 5 项测试。在 jsdom 中，从 Classic 搜索结果触发共享音频元素，模拟媒体事件。使用同一份存储重新挂载后恢复歌单。耗尽存储配额时显示 `AM-5002`，并保留上一次保存的歌单。媒体端口测试覆盖限定范围的 Range 请求、有界读取、取消和重试。
- `pnpm --filter @any-music/web typecheck` 与 `pnpm build:web` 通过。`apps/web/dist` 中的静态产物部署在子路径时仍引用同源 WAV，音频与两秒 PCM 测试文件逐字节一致。Vite 对 2.50 MB 的入口分块（gzip 后约 488 kB）给出体积警告。
- `pnpm --filter @any-music/music-workbench exec vitest run test/components/music-sources/MusicSourceWorkbench.test.ts test/features/plugins/use-workbench-modules.test.ts` 通过 18 项测试。`pnpm --filter @any-music/plugin-center test` 通过 57 项测试，`node --test scripts/test/theme-style-resources.test.mjs` 通过。`pnpm lint` 通过，仍有既有警告。
- `pnpm check:privacy`、`git diff HEAD --check` 和针对改动文件的 `oxfmt --check` 通过。Web 指南和验收记录的双语链接均可解析。

2026-12-02，在当前分支运行 `pnpm build:web`、`pnpm --filter @any-music/web test`（5 项）和 `pnpm --filter @any-music/web typecheck`，均通过。生产包由本地同一 HTTP 源提供，使用 Google Chrome 158.0.8127.37 验证。

- 搜索**同源测试**找到随包曲目。点击播放后，同源 WAV 返回 `206`，媒体元素触发 `playing`、播放满两秒并触发 `ended`。元素未静音、音量为 1；从该元素捕获的输出解码后有非零音频信号（RMS 0.102，峰值 0.153）。这验证了浏览器音频信号，不代表已测量实体扬声器的声学输出。
- 新建的**Web 验收歌单**成功加入曲目。`localStorage` 保存稳定 ID `web-test:audio:tone`，不含媒体 URL。整页刷新后歌单显示 1 首曲目；从歌单点击播放，再次播放到 `ended`，捕获信号仍非零。
- 未发现播放或歌单回归。Chrome 请求缺失的 `favicon.ico` 返回 `404`，原有 2.50 MB 入口分块警告仍在；两者均未影响本链路。其他浏览器、设备和实体扬声器输出未纳入此次检查。

2026-12-02 拆分独立分支后，在 Windows x64 上复测通过全部 5 项 Web 测试、Web 类型检查和 `pnpm build:web`。静态 `index.html` 引用相对路径资源，WAV 与源样本逐字节一致，构建只输出独立工作台页面。

本次要求的 Chrome Web 链路已通过。后续远程服务工作按独立的 [Web 宿主提案](../../../../计划/未来/Web宿主.md)拆分。
