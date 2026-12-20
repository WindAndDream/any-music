---
documentType: change-steps
runtimeScope: repository
status: passed
---

# PR branch preflight

[中文](../../../../../zh-cn/变更/验收/2026/12/PR分支预检.md)

The `pre-commit` hook uses the same topic branch naming rule as `pre-push`. The [Git Flow guide](../../../../guides/git-flow.md#daily-development-and-integration) documents fetching the PR base, checking ancestry and reviewing the complete commit list and diff before publishing.

`node --test scripts/test/git-flow.test.mjs` passed all seven tests on Windows x64. The new test exercises the commit guard on both a `feature/*` branch and a rejected `codex/*` branch.
