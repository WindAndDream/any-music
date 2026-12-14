---
documentType: future-plan
runtimeScope: repository
status: proposed
---

# Chrome acceptance on deployed Web HTTPS

[中文](../../../zh-cn/计划/未来/WebHTTPS部署Chrome验收.md)

Verify private playlists and service-independent local Classic playback in Chrome on the authorized HTTPS test deployment. Keep the scope to the existing Web entries and playlist API.

On 2026-12-02 the user selected local browser and SQLite delivery. Resume these checks when public deployment work starts. Confirm the deployed frontend build and server artifact before starting at `remote.html`. [Current local workflow](../../modules/web.md#run-locally-with-sqlite).

## Earlier local automation

2026-12-02, Windows x64, working tree based on `e52fb1b` including the existing uncommitted Web changes. Commands ran from the repository root with Node.js 24.11.1, pnpm 10.23.0 and Rust 1.91.1.

- `pnpm build:web` passed. It built both HTML entries and two bundled WAV files. Vite warned about the 2,501.52 kB minified Classic entry chunk.
- `pnpm build:web-service` passed. It built the release-mode Windows `am-web-service.exe`.
- `pnpm check:web:deployment` passed, 1 test with OpenSSL 3.5.7. Both pages and their entry assets returned `200` under the loopback HTTPS prefix. Synthetic accounts A and B each created a playlist (`201`) and listed their own data (`200`). Both retained isolation after restart on the same temporary SQLite file. A separately issued expired token returned `401` and a fresh token returned `200`. With the fixture service stopped, the API returned `502` while Classic and the original bundled WAV returned `200`.
- `pnpm --filter @any-music/web test` passed, 7 tests, including the remote account switch and Classic playlist restore on remount.
- `pnpm --filter @any-music/web typecheck` passed.
- `cargo test -p am-web-service --locked` passed, 3 integration tests.

## Chrome on the test deployment

The deployed Chrome scenarios and service operations remain pending. The following details need confirmation from the test deployment operator.

- The authorized HTTPS origin and static prefix serving both entries and proxying `<prefix>/api/v1/playlists` to the test service.
- Test accounts A and B mapped to separate service users with read and create permissions, plus the approved way to obtain a valid short-lived access token, retain it until expiry, and obtain a fresh one for the configured audience.
- The test service identifier, the operator or authorized restart, stop and start commands, and the approved outage window.
- Operator confirmation that the service will reopen the same persistent `AM_WEB_DATABASE_FILE` across restart and that the static HTTPS origin stays available during the outage.

## Remaining acceptance

Use one Chrome profile for the deployed origin and record account codes, test playlist codes, HTTP statuses and the visible result of each step.

- [ ] Open `<prefix>/remote.html`. Connect as A and B in turn, creating distinct playlists `P-A` and `P-B` (expect `201`). Disconnect between accounts and reconnect with each (expect `200`). Confirm each account sees its own test playlist and the other account’s playlist is absent.
- [ ] Connect with a valid short-lived token (expect `200`). Disconnect, wait for its expiry, then reconnect with the same token (expect `401` and the expired-session message). Connect with a fresh token and verify the account’s playlist is visible again (expect `200`).
- [ ] Restart the test Rust service on the same persistent SQLite file. Reconnect as A and B and recheck their isolated results (expect `200` for each).
- [ ] Before the outage, create `P-LOCAL` in Classic under **我的歌单**. In **发现**, search for **同源测试**, open **查看歌曲** and use the track’s **操作** menu to add it. During the approved window, stop the service and record the actual API failure. Open same-origin `<prefix>/index.html` in the same Chrome profile, confirm `P-LOCAL` is restored, then refresh the entire page and play the track from that playlist to completion.
- [ ] Once the service has been stopped, restore it even if the Classic check is interrupted. Connect again as A and B, confirm `200` and check their isolated playlists.

The loopback smoke test uses generated identities, temporary SQLite and HTTP assertions. Deployed TLS/proxy routing, real issuer renewal, the expired-session message, persistence on the operator’s database and playback during the outage remain open. Earlier local Chrome results are available in the [Web host and playlists record](../../changes/acceptance/2026/12/web-host-playlists.md) and [Classic local playlist editing record](../../changes/acceptance/2026/12/web-classic-local-playlist-editing.md). Follow the [Web deployment contract](../../modules/web.md#future-https-deployment) for configuration.
