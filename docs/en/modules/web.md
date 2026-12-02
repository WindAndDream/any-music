---
documentType: module-contract
runtimeScope: repository
---

# Web workbench

[中文](../../zh-cn/板块/Web工作台.md)

`apps/web` mounts the shared embedded workbench with the complete Classic theme. It ships one two-second synthetic WAV track with the app. In Classic, open **发现**, search for **同源测试**, and choose **查看歌曲** to play the result. Create a local playlist in **我的歌单**, then use the track’s **操作** menu to add it.

The Web adapter writes stable workbench values to the current origin’s `localStorage` under `any-music:web:`. Reloading the same origin restores the saved playlists. A quota failure surfaces `storage-write-failed` (`AM-5002`) through Classic. The workbench retains the edit in the running page for retry, and a reload uses the last successful save.

The test source resolves its stable identity to the bundled URL on demand. The shared audio element tries native playback first. The fallback HTTP port permits GET for that asset with bounded byte reads, cancellation and redirect rejection. Web uses `externalPlugins: none`. Its source is local to the build and requires no account.

Run `pnpm build:web` and serve `apps/web/dist` from one HTTP(S) origin, including its `assets` directory. Relative build URLs allow a subpath deployment. See the [change record](../changes/acceptance/web-first-workbench-flow.md) for verification.
