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
const upstreamPath = '/api/v1/playlists'
const publicPath = `${prefix}api/v1/playlists`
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

function request(origin, ca, path, token, input) {
  const body = input === undefined ? undefined : Buffer.from(JSON.stringify(input))
  const headers = token ? { Authorization: `Bearer ${token}` } : {}
  if (body) {
    headers['Content-Type'] = 'application/json'
    headers['Content-Length'] = body.length
  }
  return new Promise((resolve, reject) => {
    const client = httpsRequest(
      new URL(path, origin),
      {
        ca,
        agent: false,
        method: body ? 'POST' : 'GET',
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
  const bindings = subjects.map((subject) => ({
    subject,
    localUserId: `local-user:${randomUUID()}`,
    permissions: ['playlists:read', 'playlists:create'],
  }))
  await writeFile(
    join(fixture.path, 'issuer.pem'),
    publicKey.export({ type: 'spki', format: 'pem' }),
  )
  await writeFile(join(fixture.path, 'bindings.json'), JSON.stringify(bindings))

  const reservation = createTcpServer()
  const backendPort = await listen(reservation)
  await close(reservation)
  gateway = createHttpsServer({ key: await readFile(tlsKey), cert: ca }, (incoming, outgoing) => {
    if (incoming.url === publicPath) return proxyApi(incoming, outgoing, backendPort)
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

  const playlistRequest = (subject, input) =>
    request(origin, ca, publicPath, accessToken(privateKey, subject), input)
  service = startService(backendPort, fixture.path)
  await service.ready
  const committed = await Promise.all(
    subjects.map(async (subject) => {
      const response = await playlistRequest(subject, {
        name: subject,
        description: 'Synthetic HTTPS smoke',
      })
      assert.equal(response.status, 201)
      assert.equal(response.headers['cache-control'], 'no-store')
      const { playlist } = JSON.parse(response.body)
      assert.equal(playlist.name, subject)
      assert.equal(playlist.description, 'Synthetic HTTPS smoke')
      return playlist
    }),
  )
  assert.notEqual(committed[0].id, committed[1].id)
  const assertOwnedLists = () =>
    Promise.all(
      subjects.map(async (subject, index) => {
        const response = await playlistRequest(subject)
        assert.equal(response.status, 200)
        assert.equal(response.headers['cache-control'], 'no-store')
        assert.deepEqual(JSON.parse(response.body), {
          playlists: [committed[index]],
          canCreate: true,
        })
      }),
    )
  await assertOwnedLists()
  const expired = await request(origin, ca, publicPath, accessToken(privateKey, subjects[0], true))
  assert.equal(expired.status, 401)
  assert.equal(expired.headers['www-authenticate'], 'Bearer')
  assert.equal(expired.headers['cache-control'], 'no-store')
  assert.equal((await playlistRequest(subjects[0])).status, 200)

  await service.stop()
  service = undefined
  assert.equal((await get(publicPath)).status, 502)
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
  await assertOwnedLists()
})
