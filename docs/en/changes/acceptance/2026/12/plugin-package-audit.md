---
documentType: change-steps
runtimeScope: repository
status: passed
---

# Plugin package dependency audit

[中文](../../../../../zh-cn/变更/验收/2026/12/插件包依赖审计.md)

Restore the root Rust dependency audit in a separate change before splitting the Web delivery.

`am-plugin-package` uses `ed25519-dalek` 3.0.0 with `curve25519-dalek` 5.1.0, the first patched release for [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html). Package and revocation signatures continue to use `verify_strict` over the original domain-prefixed bytes.

On 2026-12-02, `cargo test -p am-plugin-package --all-targets --locked` passed all three tests on Windows x64 with Rust 1.91.1. `pnpm check:rust:deny` passed advisories, bans, licenses and sources under the existing policy. This scope covers dependency resolution and signature compatibility.
