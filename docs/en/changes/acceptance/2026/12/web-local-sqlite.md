---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Web local SQLite workbench

[中文](../../../../../zh-cn/变更/验收/2026/12/Web本机SQLite工作台.md)

On 2026-12-02 the user selected Web delivery in the local browser with a persistent SQLite file. The launch command serves the built playlist and Classic pages on IPv4 loopback. The playlist service stores names and optional descriptions for a single installation owner. Classic keeps its playable library in browser storage. [Local launch instructions](../../../../modules/web.md#run-locally-with-sqlite).

## Local automation

Windows x64, working tree based on `e52fb1b`, Node.js 24.11.1, pnpm 10.23.0 and Rust 1.91.1.

- `pnpm build:web` and `pnpm build:web-service` passed. Vite reported the existing 2,501.52 kB minified Classic entry chunk.
- `pnpm --filter @any-music/web test` passed 8 tests, and `pnpm --filter @any-music/web typecheck` passed. The focused shared library test passed 19 tests with `pnpm --filter @any-music/music-workbench test use-local-music-library`.
- `cargo test -p am-web-service --locked` passed 4 integration tests, including the local origin guard and same-file restart. `cargo clippy -p am-web-service --all-targets --locked -- -D warnings`, `pnpm check:native`, `pnpm check:rust:msrv` and `pnpm check:rust:deny` passed.
- `pnpm check:web:deployment` passed 1 test against a loopback HTTPS fixture with synthetic bearer identities. `pnpm start:web:local` started the release binary and the built pages served `200`.

## Local Chrome

Chrome 158.0.8127.37 used one isolated profile, the built pages and a test SQLite file reused across service restart.

- The playlist page loaded with `200`. The initial list request returned `200` and the page opened without a sign-in prompt.
- Submitting `P-LOCAL-SQLITE` returned `201`. The playlist appeared in the UI and a read-only SQLite query found the committed name.
- A full Chrome reload returned `200` for the list and restored `P-LOCAL-SQLITE`. After restarting Rust on the same file, reloading in the same profile returned `200` and restored the playlist again.
- The Classic link opened `index.html` with `200` and mounted the workbench. Separate Classic playback evidence is in the [local playlist editing record](web-classic-local-playlist-editing.md).

## Future deployment

Public HTTPS, identity-provider sign-in, real account isolation and the deployed static site's outage behavior are scheduled for the [future HTTPS scope](../../../../plans/future/web-deployed-https-acceptance.md).
