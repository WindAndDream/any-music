---
documentType: change-steps
runtimeScope: repository
status: passed
---

# First Web workbench flow

[中文](../../../../../zh-cn/变更/验收/2026/12/Web首条工作台链路.md)

The [Web entry](../../../../modules/web.md) uses the shared workbench and Classic with origin-scoped `localStorage` and one bundled synthetic test track. The requested flow covers playback, adding the track to a playlist, reload recovery and storage write failure.

- `pnpm --filter @any-music/web test` passed 5 tests. In jsdom, the Classic search result starts the shared audio element with simulated media events. The playlist survives a fresh mount with the same storage. Exhausting the storage quota reports `AM-5002` and preserves the previous saved playlist. The media port tests cover scoped Range reads, bounds, cancellation and retry.
- `pnpm --filter @any-music/web typecheck` and `pnpm build:web` passed. The static output in `apps/web/dist` references the WAV on the same origin under a deployment subpath. The emitted audio matches the two-second PCM fixture byte for byte. Vite reported a chunk size warning for the 2.50 MB entry chunk (488 kB gzip).
- `pnpm --filter @any-music/music-workbench exec vitest run test/components/music-sources/MusicSourceWorkbench.test.ts test/features/plugins/use-workbench-modules.test.ts` passed 18 tests. `pnpm --filter @any-music/plugin-center test` passed 57 tests, and `node --test scripts/test/theme-style-resources.test.mjs` passed. `pnpm lint` passed with existing warnings.
- `pnpm check:privacy`, `git diff HEAD --check` and scoped `oxfmt --check` passed. The Web guide and acceptance links resolve in both locales.

On 2026-12-02, `pnpm build:web`, `pnpm --filter @any-music/web test` (5 tests) and `pnpm --filter @any-music/web typecheck` passed on this branch. The production output was served from one local HTTP origin and checked in Google Chrome 158.0.8127.37.

- Searching for **同源测试** found the bundled track. Clicking play fetched the same-origin WAV (`206`), raised `playing`, advanced through two seconds and raised `ended`. The unmuted media element had volume 1; its captured output decoded to a nonzero signal (RMS 0.102, peak 0.153). This verifies the browser audio signal, not a physical speaker's acoustic output.
- A new **Web 验收歌单** received the track. `localStorage` saved its stable `web-test:audio:tone` ID without a media URL. After a full page reload, the playlist showed one track; clicking that track played it to `ended` again with the same nonzero captured signal.
- No playback or playlist regression was found. Chrome requested a missing `favicon.ico` (`404`), and the existing 2.50 MB entry-chunk warning remains; neither affected this flow. Other browsers, devices and physical speaker output were outside this check.

After separating the standalone branch on 2026-12-02, all 5 Web tests, Web typecheck and `pnpm build:web` passed on Windows x64. The static `index.html` references relative assets, the WAV matches the source fixture byte for byte, and the build emits only the standalone page.

The requested Chrome Web flow passed. Further remote-service work belongs to the separate [Web host proposal](../../../../plans/future/web-host.md).
