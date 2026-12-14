---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web HTTPS deployment smoke check

[中文](../../../../../zh-cn/变更/验收/2026/12/Web部署冒烟检查.md)

## Automated results

The independent Web release passed the automated check on a loopback HTTPS origin under `/music/`. The check uses the built static output, the Rust release executable and two synthetic identities.

- Both HTML entries and their JavaScript and CSS returned `200` under the configured prefix. With the service stopped, the API returned `502` and Classic's entry and bundled WAV still returned `200`. The WAV matched the source fixture byte for byte.
- Both owners created private playlists (`201`) and received only their own rows on listing (`200`). An expired token returned `401` with a Bearer challenge, and a fresh token returned `200`. Both owners received their saved playlists after restarting the release executable with the same SQLite file.

On 2026-12-02, the Windows x64 rerun used the checkout based on `e52fb1b` with the deployment smoke check present. `pnpm build:web` produced `apps/web/dist` and `pnpm build:web-service` produced `target/release/am-web-service.exe`. Both builds passed. Vite reported a size warning for the 2.50 MB Classic entry chunk.

`pnpm check:web:deployment` passed (1 test) with Node.js 24.11.1, pnpm 10.23.0, OpenSSL 3.5.7 from Git for Windows and the release executable built with Rust 1.91.1. `pnpm --filter @any-music/web test` (7 tests), `pnpm --filter @any-music/web typecheck` and `cargo test -p am-web-service --locked` (3 tests) also passed.

See the [future deployed-origin browser checks](../../../../plans/future/web-deployed-https-acceptance.md) for the public HTTPS scenarios.
