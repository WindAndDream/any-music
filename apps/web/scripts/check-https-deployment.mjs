import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { generateKeyPairSync, randomUUID, sign } from 'node:crypto'
import { once } from 'node:events'
import { access, mkdtempDisposable, readdir, readFile, writeFile } from 'node:fs/promises'
import { request as httpRequest } from 'node:http'
import { createServer as createHttpsServer, request as httpsRequest } from 'node:https'
import { createServer as createTcpServer } from 'node:net'
import { tmpdir } from 'node:os'
import { extname, join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'

const host = '127.0.0.1'
const prefix = '/music/'
const apiPublicPrefix = `${prefix}api/v1/`
const issuer = 'https://identity.example.test'
const audience = 'any-music-web-smoke'
const dist = new URL('../dist/', import.meta.url)
const executable = fileURLToPath(
  new URL(
    `../../../target/release/am-web-service${process.platform === 'win32' ? '.exe' : ''}`,
    import.meta.url,
  ),
)
const contentTypes = {
  '.css': 'text/css',
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript',
  '.wav': 'audio/wav',
}
const samplePng = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0])

async function listen(server) {
  await once(server.listen(0, host), 'listening')
  return server.address().port
}

function close(server) {
  return new Promise((resolve, reject) =>
    server.close((error) => (error ? reject(error) : resolve())),
  )
}

function startService(port, directory) {
  const child = spawn(executable, [], {
    env: {
      ...process.env,
      AM_WEB_BIND: host,
      AM_WEB_PORT: String(port),
      AM_WEB_AUTH_ISSUER: issuer,
      AM_WEB_AUTH_AUDIENCE: audience,
      AM_WEB_AUTH_PUBLIC_KEY_FILE: join(directory, 'issuer.pem'),
      AM_WEB_BINDINGS_FILE: join(directory, 'bindings.json'),
      AM_WEB_DATABASE_FILE: join(directory, 'playlists.sqlite3'),
    },
    stdio: ['ignore', 'pipe', 'inherit'],
    windowsHide: true,
  })
  const exited = once(child, 'close')
  const ready = Promise.race([
    once(child.stdout, 'data', { signal: AbortSignal.timeout(8_000) }),
    exited.then(([code]) => assert.fail(`Web service exited before listening (exit ${code})`)),
  ])
  return {
    ready,
    async stop() {
      child.kill()
      await exited
    },
  }
}

function proxyApi(incoming, outgoing, port) {
  const upstreamPath = incoming.url.slice(prefix.length - 1)
  const upstream = httpRequest(
    {
      host,
      port,
      path: upstreamPath,
      method: incoming.method,
      headers: { ...incoming.headers, host, connection: 'close' },
      signal: AbortSignal.timeout(5_000),
    },
    (response) => {
      outgoing.writeHead(response.statusCode, response.headers)
      response.pipe(outgoing)
    },
  )
  upstream.once('error', () => {
    if (outgoing.headersSent) outgoing.destroy()
    else outgoing.writeHead(502).end()
  })
  incoming.pipe(upstream)
}

function request(origin, ca, path, options = {}) {
  const { method, token, json, body: rawBody, contentType, headers: extraHeaders } = options
  let body = rawBody
  const headers = { ...extraHeaders }
  if (token) headers.Authorization = `Bearer ${token}`
  if (json !== undefined) {
    body = Buffer.from(JSON.stringify(json))
    headers['Content-Type'] = 'application/json'
  } else if (contentType) {
    headers['Content-Type'] = contentType
  }
  if (body !== undefined) {
    headers['Content-Length'] = body.length
  }
  const resolvedMethod = method ?? (body !== undefined ? 'POST' : 'GET')
  return new Promise((resolve, reject) => {
    const client = httpsRequest(
      new URL(path, origin),
      {
        ca,
        agent: false,
        method: resolvedMethod,
        headers,
        signal: AbortSignal.timeout(5_000),
      },
      async (response) => {
        try {
          const chunks = []
          for await (const chunk of response) chunks.push(chunk)
          resolve({
            status: response.statusCode,
            headers: response.headers,
            body: Buffer.concat(chunks),
          })
        } catch (error) {
          reject(error)
        }
      },
    )
    client.once('error', reject)
    client.end(body)
  })
}

function accessToken(privateKey, subject, expired = false) {
  const now = Math.floor(Date.now() / 1000)
  const claims = {
    iss: issuer,
    aud: audience,
    sub: subject,
    iat: now - 120,
    exp: expired ? now - 1 : now + 120,
  }
  const parts = [{ alg: 'RS256', typ: 'at+jwt' }, claims]
    .map((part) => Buffer.from(JSON.stringify(part)).toString('base64url'))
    .join('.')
  return `${parts}.${sign('sha256', Buffer.from(parts), privateKey).toString('base64url')}`
}

test('Web release over a same-origin HTTPS subpath', { timeout: 30_000 }, async (t) => {
  await access(executable)
  const assets = await readdir(new URL('assets/', dist))
  const pages = ['index.html', 'remote.html']
  const files = new Map(
    [...pages, ...assets.map((name) => `assets/${name}`)].map((name) => [
      `${prefix}${name}`,
      new URL(name, dist),
    ]),
  )
  const fixture = await mkdtempDisposable(join(tmpdir(), 'any-music-web-smoke-'))
  let service
  let gateway
  t.after(async () => {
    try {
      await Promise.all([service?.stop(), gateway?.listening && close(gateway)])
    } finally {
      await fixture.remove()
    }
  })

  const tlsKey = join(fixture.path, 'tls.key')
  const tlsCert = join(fixture.path, 'tls.crt')
  execFileSync(
    'openssl',
    [
      'req',
      '-new',
      '-x509',
      '-newkey',
      'ec',
      '-pkeyopt',
      'ec_paramgen_curve:P-256',
      '-nodes',
      '-keyout',
      tlsKey,
      '-out',
      tlsCert,
      '-subj',
      `/CN=${host}`,
      '-addext',
      `subjectAltName=IP:${host}`,
      '-days',
      '1',
    ],
    { stdio: ['ignore', 'ignore', 'pipe'], timeout: 5_000, windowsHide: true },
  )
  const ca = await readFile(tlsCert)
  const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 })
  const subjects = ['smoke-alice', 'smoke-bob']
  const readerSubject = 'smoke-reader'
  const bindings = [
    ...subjects.map((subject) => ({
      subject,
      localUserId: `local-user:${randomUUID()}`,
      permissions: [
        'playlists:read',
        'playlists:create',
        'playlists:write',
        'library:read',
        'library:write',
      ],
    })),
    {
      subject: readerSubject,
      localUserId: `local-user:${randomUUID()}`,
      permissions: ['playlists:read'],
    },
  ]
  await writeFile(
    join(fixture.path, 'issuer.pem'),
    publicKey.export({ type: 'spki', format: 'pem' }),
  )
  await writeFile(join(fixture.path, 'bindings.json'), JSON.stringify(bindings))

  const reservation = createTcpServer()
  const backendPort = await listen(reservation)
  await close(reservation)
  gateway = createHttpsServer({ key: await readFile(tlsKey), cert: ca }, (incoming, outgoing) => {
    if (incoming.url?.startsWith(apiPublicPrefix)) return proxyApi(incoming, outgoing, backendPort)
    const file = files.get(incoming.url)
    if (!file) return outgoing.writeHead(404).end()
    readFile(file).then(
      (body) =>
        outgoing
          .writeHead(200, {
            'content-type': contentTypes[extname(file.pathname)] ?? 'application/octet-stream',
          })
          .end(body),
      () => outgoing.writeHead(500).end(),
    )
  })
  const origin = `https://${host}:${await listen(gateway)}`
  const get = (path) => request(origin, ca, path)
  const api = (subpath, options = {}) =>
    request(origin, ca, `${apiPublicPrefix}${subpath}`, options)

  await Promise.all(
    pages.map(async (page) => {
      const path = `${prefix}${page}`
      const html = await get(path)
      assert.equal(html.status, 200, page)
      assert.match(html.headers['content-type'], /^text\/html/)
      const references = [...html.body.toString().matchAll(/\b(?:src|href)="([^"]+)"/g)].map(
        (match) => match[1],
      )
      for (const extension of ['.js', '.css']) {
        assert(
          references.some((reference) => reference.endsWith(extension)),
          `${page} needs a ${extension} asset`,
        )
      }
      await Promise.all(
        references.map(async (reference) => {
          const url = new URL(reference, new URL(path, origin))
          assert.equal(url.origin, origin)
          assert(
            url.pathname.startsWith(`${prefix}assets/`),
            `${page} must resolve assets under ${prefix}`,
          )
          const asset = await get(url.pathname)
          assert.equal(asset.status, 200, url.pathname)
          assert.equal(asset.headers['content-type'], contentTypes[extname(url.pathname)])
        }),
      )
    }),
  )

  service = startService(backendPort, fixture.path)
  await service.ready

  const assertHealth = async () => {
    const response = await api('health')
    assert.equal(response.status, 200)
    assert.equal(response.headers['cache-control'], 'no-store')
    assert.equal(response.headers['x-content-type-options'], 'nosniff')
    assert.deepEqual(JSON.parse(response.body), {
      status: 'ok',
      mode: 'remote-service',
      schemaVersion: 3,
    })
  }
  await assertHealth()

  const committed = await Promise.all(
    subjects.map(async (subject, index) => {
      const token = accessToken(privateKey, subject)
      const trackId = `test-source:audio:smoke-${index + 1}`

      const createdPlaylist = await api('playlists', {
        method: 'POST',
        token,
        json: { name: subject, description: 'Synthetic HTTPS smoke' },
      })
      assert.equal(createdPlaylist.status, 201)
      assert.equal(createdPlaylist.headers['cache-control'], 'no-store')
      assert.equal(createdPlaylist.headers.etag, '"1"')
      const { playlist } = JSON.parse(createdPlaylist.body)
      assert.equal(playlist.name, subject)
      assert.equal(playlist.description, 'Synthetic HTTPS smoke')

      const savedTrack = await api(`library/tracks/${encodeURIComponent(trackId)}`, {
        method: 'PUT',
        token,
        json: {
          track: {
            id: trackId,
            title: `Smoke Track ${index + 1}`,
            artists: [{ id: `artist:${index + 1}`, name: 'Synthetic Artist' }],
            durationMs: 2_000,
            source: {
              pluginId: 'test-source',
              mediaKind: 'audio',
              resourceId: `smoke-res-${index + 1}`,
            },
          },
          favoritedAtMs: 1_700_000_001_000 + index,
          addedAtMs: 1_700_000_000_000 + index,
        },
      })
      assert.equal(savedTrack.status, 200)
      assert.equal(savedTrack.headers['cache-control'], 'no-store')

      const boundTracks = await api(`playlists/${encodeURIComponent(playlist.id)}/tracks`, {
        method: 'PUT',
        token,
        json: { trackIds: [trackId], expectedRevision: 1 },
      })
      assert.equal(boundTracks.status, 200)
      assert.equal(boundTracks.headers.etag, '"2"')

      const coverBytes = Buffer.concat([samplePng, Buffer.from(`owner-${index}`)])
      const uploadedCover = await api('covers', {
        method: 'POST',
        token,
        body: coverBytes,
        contentType: 'image/png',
      })
      assert.equal(uploadedCover.status, 201)
      assert.equal(uploadedCover.headers['cache-control'], 'no-store')
      assert.match(uploadedCover.headers.etag, /^"sha256-[0-9a-f]{64}"$/)
      const { cover } = JSON.parse(uploadedCover.body)
      assert.equal(cover.mimeType, 'image/png')
      assert.equal(cover.sizeBytes, coverBytes.length)

      const attachedCover = await api(`playlists/${encodeURIComponent(playlist.id)}`, {
        method: 'PATCH',
        token,
        json: { coverId: cover.coverId, expectedRevision: 2 },
      })
      assert.equal(attachedCover.status, 200)
      assert.equal(attachedCover.headers.etag, '"3"')

      const savedHistory = await api(`library/history/${encodeURIComponent(trackId)}`, {
        method: 'PUT',
        token,
        json: {
          startedAtMs: 1_700_000_002_000,
          updatedAtMs: 1_700_000_003_000,
          positionMs: 1_000,
          durationMs: 2_000,
          completed: false,
          playCount: 1,
        },
      })
      assert.equal(savedHistory.status, 200)

      const updatedSettings = await api('library/settings', {
        method: 'PATCH',
        token,
        json: { displayName: `Display ${subject}`, historyLimit: 120 + index },
      })
      assert.equal(updatedSettings.status, 200)

      const savedNamespace = await api('namespaces/workbench/theme', {
        method: 'PUT',
        token,
        json: { value: { themeId: 'classic', owner: subject } },
      })
      assert.equal(savedNamespace.status, 200)

      return {
        subject,
        playlist,
        trackId,
        coverId: cover.coverId,
        coverBytes,
        coverEtag: uploadedCover.headers.etag,
        displayName: `Display ${subject}`,
        historyLimit: 120 + index,
      }
    }),
  )
  assert.notEqual(committed[0].playlist.id, committed[1].playlist.id)
  assert.notEqual(committed[0].coverId, committed[1].coverId)

  const assertOwnedState = () =>
    Promise.all(
      committed.map(async (owner, index) => {
        const token = accessToken(privateKey, owner.subject)
        const other = committed[1 - index]

        const listResponse = await api('playlists', { token })
        assert.equal(listResponse.status, 200)
        assert.equal(listResponse.headers['cache-control'], 'no-store')
        assert.deepEqual(JSON.parse(listResponse.body), {
          playlists: [owner.playlist],
          canCreate: true,
        })

        const libraryResponse = await api('library', { token })
        assert.equal(libraryResponse.status, 200)
        assert.equal(libraryResponse.headers['cache-control'], 'no-store')
        const libraryEtag = libraryResponse.headers.etag
        assert.match(libraryEtag, /^"lib-\d+"$/)
        const snapshot = JSON.parse(libraryResponse.body)
        assert.equal(snapshot.profile.displayName, owner.displayName)
        assert.equal(snapshot.settings.historyLimit, owner.historyLimit)
        assert.equal(snapshot.tracks.length, 1)
        assert.equal(snapshot.tracks[0].track.id, owner.trackId)
        assert.equal(snapshot.playlists.length, 1)
        assert.equal(snapshot.playlists[0].id, owner.playlist.id)
        assert.equal(snapshot.playlists[0].coverId, owner.coverId)
        assert.deepEqual(snapshot.playlists[0].trackIds, [owner.trackId])
        assert.equal(snapshot.history.length, 1)
        assert.equal(snapshot.history[0].trackId, owner.trackId)

        const notModified = await api('library', {
          token,
          headers: { 'If-None-Match': libraryEtag },
        })
        assert.equal(notModified.status, 304)

        const namespaceResponse = await api('namespaces/workbench/theme', { token })
        assert.equal(namespaceResponse.status, 200)
        assert.deepEqual(JSON.parse(namespaceResponse.body).value, {
          themeId: 'classic',
          owner: owner.subject,
        })

        const coverResponse = await api(`covers/${encodeURIComponent(owner.coverId)}`, { token })
        assert.equal(coverResponse.status, 200)
        assert.equal(coverResponse.headers['content-type'], 'image/png')
        assert.equal(coverResponse.headers.etag, owner.coverEtag)
        assert.deepEqual(coverResponse.body, owner.coverBytes)

        const coverNotModified = await api(`covers/${encodeURIComponent(owner.coverId)}`, {
          token,
          headers: { 'If-None-Match': owner.coverEtag },
        })
        assert.equal(coverNotModified.status, 304)

        const crossCover = await api(`covers/${encodeURIComponent(other.coverId)}`, { token })
        assert.equal(crossCover.status, 404)
        const crossPlaylist = await api(`playlists/${encodeURIComponent(other.playlist.id)}`, {
          token,
        })
        assert.equal(crossPlaylist.status, 404)

        const sourcesResponse = await api('sources', { token })
        assert.equal(sourcesResponse.status, 200)
        assert.deepEqual(JSON.parse(sourcesResponse.body), { sources: [] })
      }),
    )

  await assertOwnedState()

  const expired = await api('playlists', { token: accessToken(privateKey, subjects[0], true) })
  assert.equal(expired.status, 401)
  assert.equal(expired.headers['www-authenticate'], 'Bearer')
  assert.equal(expired.headers['cache-control'], 'no-store')

  const readerToken = accessToken(privateKey, readerSubject)
  const readerPlaylists = await api('playlists', { token: readerToken })
  assert.equal(readerPlaylists.status, 200)
  assert.deepEqual(JSON.parse(readerPlaylists.body), { playlists: [], canCreate: false })
  assert.equal((await api('library', { token: readerToken })).status, 403)
  assert.equal((await api('sources', { token: readerToken })).status, 403)
  assert.equal(
    (
      await api('playlists', {
        method: 'POST',
        token: readerToken,
        json: { name: 'Forbidden' },
      })
    ).status,
    403,
  )

  await service.stop()
  service = undefined
  assert.equal((await api('health')).status, 502)
  assert.equal((await api('playlists')).status, 502)
  const classic = await get(`${prefix}index.html`)
  assert.equal(classic.status, 200)
  const audio = assets.find((name) => /^test-track-.*\.wav$/.test(name))
  assert(audio, 'Classic must ship the bundled audio fixture')
  const media = await get(`${prefix}assets/${audio}`)
  assert.equal(media.status, 200)
  assert.equal(media.headers['content-type'], 'audio/wav')
  assert.deepEqual(
    media.body,
    await readFile(new URL('../src/assets/test-track.wav', import.meta.url)),
  )

  service = startService(backendPort, fixture.path)
  await service.ready
  await assertHealth()
  await assertOwnedState()
})
