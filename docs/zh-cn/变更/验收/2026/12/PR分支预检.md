---
documentType: change-steps
runtimeScope: repository
status: passed
---

# PR 分支预检

[English](../../../../../en/changes/acceptance/2026/12/pr-branch-preflight.md)

`pre-commit` 和 `pre-push` 使用同一套任务分支命名规则。[Git Flow 指引](../../../../开发指南/GitFlow团队规范.md#日常开发与评审)记录了发布前获取 PR 基线、检查祖先关系、核对完整提交列表和差异的步骤。

Windows x64 上运行 `node --test scripts/test/git-flow.test.mjs`，七项测试全部通过。新增用例验证提交检查接受 `feature/*` 分支并拒绝 `codex/*` 分支。
