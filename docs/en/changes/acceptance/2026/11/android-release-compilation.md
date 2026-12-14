---
documentType: change-steps
runtimeScope: tauri
status: passed
---

# Restore Android release compilation

[中文](../../../../../zh-cn/变更/验收/2026/11/Android发布编译.md)

Unblock release PR #34 and detect desktop API leaks into Android before the next release. The [failed candidate build](https://github.com/WindAndDream/any-music/actions/runs/46036941839) reported `E0599` from embedded account WebView lifecycle and geometry on Android arm64 and x64.

- [x] Compile child WebView closing, geometry and focus operations for desktop only. Keep catalog ownership validation on Windows and in tests.
- [x] Run the existing Android arm64 native check as part of required repository CI. Both Android ABIs remain in the release packaging matrix.
- [x] Reproduce `E0599` locally and verify the fix with `pnpm check:mobile:android`. `pnpm check:mobile:boundaries` and `actionlint` also passed.
- [x] Build unsigned APKs and AABs with `pnpm build:mobile:android x86_64 --release` and `pnpm build:mobile:android aarch64 --release` on Windows x64 using NDK 30.0.16248370 and OpenJDK 25.0.3. `pnpm test`, `pnpm check:native`, `pnpm check:rust:msrv` and `pnpm check:rust:deny` passed.
- [x] The [required Android CI job on PR #35](https://github.com/WindAndDream/any-music/actions/runs/46042220899/job/140652552981) passed. The [rebuilt PR #34 candidate at `da845c9`](https://github.com/WindAndDream/any-music/actions/runs/46043745075) passed arm64 native CI and both arm64 and x64 packaging jobs. The [v0.2.0 release](https://github.com/WindAndDream/any-music/releases/tag/v0.2.0) includes signed APKs and AABs for both ABIs.

Accepted on 2026-11-29 for compilation and packaging. Signed-build behavior on devices and distribution channel checks remain in [Android release acceptance](../../android-release.md).
