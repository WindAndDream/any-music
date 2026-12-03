---
documentType: module-contract
runtimeScope: repository
---

# Web workbench

[中文](../../zh-cn/板块/Web工作台.md)

`apps/web` mounts the shared embedded workbench with the complete Classic theme. It ships two distinct two-second synthetic WAV tracks. In Classic, open **发现**, search for **同源测试**, and choose **查看歌曲** to play the results. Create a local playlist in **我的歌单**, then use each track’s **操作** menu to add it. Open the playlist to rename it under **歌单信息**, reorder tracks using their covers, or remove selected tracks through **操作器**. [Local playlist editing verification](../changes/acceptance/web-classic-local-playlist-editing.md).

The Web adapter writes stable workbench values to the current origin’s `localStorage` under `any-music:web:`. Reloading the same origin restores the saved playlists. A quota failure surfaces `storage-write-failed` (`AM-5002`) through Classic. The workbench retains the edit in the running page for retry, and a reload uses the last successful save.

The test source resolves each stable track identity to its bundled URL on demand. The shared audio element tries native playback first. The fallback HTTP port permits GET for those exact assets with bounded byte reads, cancellation and redirect rejection. Web uses `externalPlugins: none`. Its source is local to the build and requires no account.

Run `pnpm build:web` and serve `apps/web/dist` from one HTTP(S) origin, including its `assets` directory. Relative build URLs allow a subpath deployment. See the [change record](../changes/acceptance/web-first-workbench-flow.md) for verification.

## Private remote playlists

`crates/am-web-service` is the Web platform's independently deployable Rust backend. It uses Axum and SQLite and belongs to the root Cargo workspace. `GET /api/v1/playlists` returns private playlist summaries and `canCreate`. `POST /api/v1/playlists` accepts exactly `name` and optional `description`, normalizes Unicode and whitespace, enforces case-insensitive uniqueness and returns the committed playlist. Reads and writes use the resolved owner's scope. Requests accept up to 4 KiB of JSON and each owner can create up to 1,000 playlists. SQLite retains the existing version-1 schema and stores stable IDs, names, descriptions and creation times.

The configured issuer supplies short-lived RS256 access JWTs with `typ: at+jwt`, `iss`, `aud`, `sub`, `iat` and `exp`. The service checks the pinned public key, exact issuer, dedicated audience, expiry and a ten-minute maximum token age. A configured subject binding defines the service-local user and its permissions. A missing or invalid token returns 401. An unbound subject or missing operation permission returns 403. Responses use `Cache-Control: no-store` and carry structured `AppErrorState` for failures. [JWT verification options](https://docs.rs/jsonwebtoken/12.0.0/jsonwebtoken/struct.Validation.html).

`remote.html` opens the remote playlist page. Supply an access token issued for this service to list playlists and, when allowed, create one. The page keeps the token and results in memory. Disconnecting clears them and cancels requests. The standalone Classic entry continues to use its browser library. [User and resource ownership](web-host-ownership.md).

### Deployment

1. Run `pnpm build:web-service` to build the Rust executable. Deploy `target/release/am-web-service` (`am-web-service.exe` on Windows) for the server's operating system and architecture, then start it with the environment below. Keep the SQLite database and binding file in a private service directory outside the document root.
2. Deploy the `pnpm build:web` output as static files on an HTTPS origin. On that origin, forward `api/v1/playlists` under the same static prefix to upstream `/api/v1/playlists`. Preserve the HTTP method, bearer header and request body. For example, a page at `/music/remote.html` calls `/music/api/v1/playlists`. Keep authorization headers and request bodies out of proxy logs. Use a loopback address for direct local testing.
3. Provision bindings before startup. Multiple verified subjects may share an owner only when the operator gives them the same local user ID. To revoke a binding or rotate the verification key, update the configuration and restart the service. Keep a single service instance over its persistent database for this slice.

| Environment variable          | Value                                                                                                                                                                             |
| ----------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AM_WEB_AUTH_ISSUER`          | Exact HTTPS issuer, for example `https://identity.example.test`                                                                                                                   |
| `AM_WEB_AUTH_AUDIENCE`        | Dedicated audience, for example `any-music-web`                                                                                                                                   |
| `AM_WEB_AUTH_PUBLIC_KEY_FILE` | Identity provider's RSA public key as SPKI PEM                                                                                                                                    |
| `AM_WEB_BINDINGS_FILE`        | JSON array of entries such as `{"subject":"example-subject","localUserId":"local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee","permissions":["playlists:read","playlists:create"]}` |
| `AM_WEB_DATABASE_FILE`        | File in the service-owned persistent directory                                                                                                                                    |
| `AM_WEB_BIND`, `AM_WEB_PORT`  | Listener address and port, default `127.0.0.1:8787`                                                                                                                               |

The remote page needs `playlists:read` to connect. An API client with only `playlists:create` can create a playlist without reading the collection. Provider sign-in and account provisioning are operator-managed for this slice. See the [remote playlist acceptance record](../changes/acceptance/web-host-playlists.md).
