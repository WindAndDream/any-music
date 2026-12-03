# Web backend

Read the [Web module](../../docs/en/modules/web.md) and [user ownership inventory](../../docs/en/modules/web-host-ownership.md).

- Keep the executable in the root Cargo workspace and Web frontend composition in `apps/web`. The backend owns its HTTP, verified bearer bindings and SQLite database. It has no dependency on Tauri or plugin authority.
- Resolve actors before dispatching named operations. Store queries use the resolved owner and validate names inside the insert transaction.
- The explicit local launcher serves the built pages on `127.0.0.1` and resolves same-origin requests to the installation owner. Keep its SQLite file outside the static directory. The API-only mode continues to require a verified bearer.
- Run `cargo test -p am-web-service --locked` and `pnpm build:web-service` from the root. Loopback tests use synthetic identities. Live browser or provider inspection requires an explicit request.
