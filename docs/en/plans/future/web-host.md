---
documentType: future-plan
runtimeScope: repository
status: proposed
---

# Headless host and Web entry

[中文](../../../zh-cn/计划/未来/Web宿主.md)

**Proposed service expansion.** The [Web module](../../modules/web.md) describes the independent Classic entry and the first remote private playlist service. Extend the named host operations and the [ownership inventory](../../modules/web-host-ownership.md) as local multi-user support and verified bindings evolve. Keep native and provider transport in their adapters.

| Scope                               | Next design and exit                                                                                                                                                                                               |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| F01–F03, J04 · host API and browser | Extend the first scoped playlist operations as local migration, provider binding lifecycle and further named operations become ready.                                                                              |
| H01–H06 · jobs, caching and assets  | Introduce bounded leases/retry/Outbox only for real restart needs. Measure a local cache before adding a sidecar. Shared cache or remote assets follow demonstrated load, invalidation and degraded-mode behavior. |
| I01–I03 · scaling and isolation     | Validate migrations/recovery, tenant ownership and worker fencing. Add partitioning, pooled connections, RLS or multiple workers only when the chosen storage/service needs them.                                  |
| J01–J03 · runtime acceptance        | Verify desktop artifacts and Android/iOS release gates separately from the Web deploy. Source credentials and native execution remain runtime-scoped.                                                              |

Support standalone offline, private self-hosted and public service deployment through configuration. A standalone runtime needs no HTTP listener or cache sidecar. Optional service business stays in [its own layer](optional-services.md).
