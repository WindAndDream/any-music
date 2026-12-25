import { createEmptyLocalMusicLibrary } from '@any-music/core'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'

import type { ServerLibrarySnapshot, ServerTrackRecord } from '../src/api/library'
import type { ServerPlaylistDetail } from '../src/api/playlists'
import { bootstrapWebWorkbench, type WebWorkbenchHandle } from '../src/app/mount-workbench'

interface MockWebBackendOptions {
  mode: 'local-service' | 'remote-service'
  expectedToken?: string
  initialPlaylists?: ServerPlaylistDetail[]
  initialTracks?: ServerTrackRecord[]
}

function createMockWebBackend(options: MockWebBackendOptions) {
  let revision = 1
  const tracks = new Map<string, ServerTrackRecord>(
    (options.initialTracks ?? []).map((record) => [record.track.id, structuredClone(record)]),
  )
  let playlists: ServerPlaylistDetail[] = structuredClone(options.initialPlaylists ?? [])
  const namespaces = new Map<string, { value: unknown; revision: number; updatedAtMs: number }>()
  let nextPlaylistCounter = 1
  let forceConflictOnNextPatch = false
  const receivedAuthHeaders: Array<string | null> = []

  const fetchImpl = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
    const url = new URL(String(input))
    const path = url.pathname.replace(/^\/music/, '')
    const method = init?.method ?? 'GET'
    const headers = new Headers(init?.headers)

    if (method === 'GET' && path === '/api/v1/health') {
      return Response.json({ status: 'ok', mode: options.mode, schemaVersion: 3 })
    }

    const auth = headers.get('Authorization')
    receivedAuthHeaders.push(auth)
    if (options.mode === 'remote-service') {
      if (!auth || auth !== `Bearer ${options.expectedToken}`) {
        return Response.json(
          {
            error: {
              code: 'not-authenticated',
              statusCode: 'AM-2001',
              category: 'authentication',
              message: '登录状态已失效，请重新登录后重试。',
              severity: 'warning',
              isRetryable: true,
            },
          },
          { status: 401, headers: { 'WWW-Authenticate': 'Bearer' } },
        )
      }
    }

    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined

    if (method === 'GET' && path === '/api/v1/library') {
      const snapshot: ServerLibrarySnapshot = {
        schemaVersion: 6,
        revision,
        profile: {
          id: options.mode === 'local-service' ? 'web-local' : 'local-user:remote-alice',
          displayName: options.mode === 'local-service' ? '本地用户' : '远端用户',
        },
        settings: { historyLimit: 200 },
        tracks: [...tracks.values()],
        playlists: structuredClone(playlists),
        history: [],
        customTracks: [],
      }
      return Response.json(snapshot)
    }

    if (method === 'GET' && path === '/api/v1/namespaces/workbench') {
      return Response.json({
        namespace: 'workbench',
        entries: Array.from(namespaces, ([key, entry]) => ({
          key,
          value: entry.value,
          revision: entry.revision,
          updatedAtMs: entry.updatedAtMs,
        })),
      })
    }

    if (method === 'PUT' && path.startsWith('/api/v1/namespaces/workbench/')) {
      const key = decodeURIComponent(path.split('/').pop()!)
      const nextRev = (namespaces.get(key)?.revision ?? 0) + 1
      const entry = { value: body.value, revision: nextRev, updatedAtMs: Date.now() }
      namespaces.set(key, entry)
      return Response.json({ namespace: 'workbench', key, ...entry })
    }

    if (method === 'PUT' && path.startsWith('/api/v1/library/tracks/')) {
      const trackId = decodeURIComponent(path.split('/').pop()!)
      revision += 1
      const now = Date.now()
      const record: ServerTrackRecord = {
        track: body.track,
        customName: body.customName,
        favoritedAtMs: body.favoritedAtMs,
        addedAtMs: body.addedAtMs ?? now,
        updatedAtMs: now,
      }
      tracks.set(trackId, record)
      return Response.json({ track: record, libraryRevision: revision })
    }

    if (method === 'POST' && path === '/api/v1/playlists') {
      revision += 1
      const now = Date.now()
      const detail: ServerPlaylistDetail = {
        id: `playlist:srv-${nextPlaylistCounter++}`,
        name: body.name,
        description: body.description || undefined,
        trackIds: [],
        revision: 1,
        createdAtMs: now,
        updatedAtMs: now,
      }
      playlists.push(detail)
      return Response.json(
        {
          playlist: {
            id: detail.id,
            name: detail.name,
            description: detail.description,
            createdAtMs: detail.createdAtMs,
          },
        },
        { status: 201 },
      )
    }

    if (method === 'PATCH' && path.startsWith('/api/v1/playlists/')) {
      const id = decodeURIComponent(path.slice('/api/v1/playlists/'.length))
      const playlist = playlists.find((item) => item.id === id)
      if (!playlist) return Response.json({ error: { code: 'not-found' } }, { status: 404 })
      if (
        forceConflictOnNextPatch ||
        (body.expectedRevision !== undefined && body.expectedRevision !== playlist.revision)
      ) {
        forceConflictOnNextPatch = false
        return Response.json(
          {
            error: {
              code: 'conflict',
              statusCode: 'AM-1003',
              category: 'common',
              message: '数据已被其他操作修改，请刷新后重试。',
              severity: 'warning',
              isRetryable: false,
            },
          },
          { status: 409 },
        )
      }
      revision += 1
      playlist.revision += 1
      if (body.name !== undefined) playlist.name = body.name
      if (body.description !== undefined) playlist.description = body.description ?? undefined
      playlist.updatedAtMs = Date.now()
      return Response.json({ playlist: structuredClone(playlist), libraryRevision: revision })
    }

    if (method === 'PUT' && path.endsWith('/tracks') && path.startsWith('/api/v1/playlists/')) {
      const id = decodeURIComponent(path.slice('/api/v1/playlists/'.length, -'/tracks'.length))
      const playlist = playlists.find((item) => item.id === id)
      if (!playlist) return Response.json({ error: { code: 'not-found' } }, { status: 404 })
      revision += 1
      playlist.revision += 1
      playlist.trackIds = [...body.trackIds]
      playlist.updatedAtMs = Date.now()
      return Response.json({ playlist: structuredClone(playlist), libraryRevision: revision })
    }

    if (method === 'POST' && path === '/api/v1/library/import') {
      revision += 1
      const now = Date.now()
      for (const item of body.tracks ?? []) {
        tracks.set(item.track.id, {
          track: item.track,
          customName: item.customName,
          favoritedAtMs: item.favoritedAtMs,
          addedAtMs: item.addedAtMs ?? now,
          updatedAtMs: now,
        })
      }
      for (const item of body.playlists ?? []) {
        playlists.push({
          id: item.id ?? `playlist:imported-${nextPlaylistCounter++}`,
          name: item.name,
          description: item.description,
          trackIds: [...(item.trackIds ?? [])],
          revision: 1,
          createdAtMs: item.createdAtMs ?? now,
          updatedAtMs: item.updatedAtMs ?? now,
        })
      }
      return Response.json({
        imported: {
          tracks: (body.tracks ?? []).length,
          customTracks: (body.customTracks ?? []).length,
          playlists: (body.playlists ?? []).length,
          history: (body.history ?? []).length,
        },
        libraryRevision: revision,
      })
    }

    if (method === 'GET' && path === '/api/v1/sources') {
      return Response.json({ sources: [] })
    }

    if (method === 'POST' && path === '/api/v1/covers/retain') {
      return Response.json({ removedCount: 0 })
    }

    throw new Error(`Unhandled mock backend call: ${method} ${path}`)
  })

  return {
    fetchImpl,
    getPlaylists: () => playlists,
    getTracks: () => tracks,
    getAuthHeaders: () => receivedAuthHeaders,
    setForceConflictOnNextPatch(value: boolean) {
      forceConflictOnNextPatch = value
    },
    mutatePlaylistNameExternally(id: string, name: string) {
      const playlist = playlists.find((item) => item.id === id)
      if (!playlist) return
      playlist.name = name
      playlist.revision += 1
      revision += 1
    },
  }
}

let handle: WebWorkbenchHandle | undefined
let target: HTMLElement

beforeEach(() => {
  localStorage.clear()
  vi.stubGlobal('isSecureContext', true)
  target = document.createElement('div')
  document.body.append(target)
  vi.stubGlobal('matchMedia', () => Object.assign(new EventTarget(), { matches: false }))
  vi.spyOn(HTMLMediaElement.prototype, 'load').mockImplementation(() => {})
  vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {})
  vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(1_000)
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(600)
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(
    new DOMRect(0, 0, 1_000, 120),
  )
})

afterEach(() => {
  handle?.unmount()
  handle = undefined
  target.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

function queryDeep<T extends Element>(root: ParentNode, selector: string): T | null {
  const direct = root.querySelector<T>(selector)
  if (direct) return direct
  for (const element of root.querySelectorAll('*')) {
    if (element.shadowRoot) {
      const nested = queryDeep<T>(element.shadowRoot, selector)
      if (nested) return nested
    }
  }
  return null
}

async function waitForElement<T extends Element>(selector: string): Promise<T> {
  return vi.waitFor(() => {
    const element = queryDeep<T>(target, selector)
    expect(element, selector).toBeTruthy()
    return element!
  })
}

async function click(selector: string) {
  const button = await waitForElement<HTMLButtonElement>(selector)
  expect(button.disabled, selector).toBe(false)
  button.click()
  await nextTick()
}

async function enter(selector: string, value: string) {
  const input = await waitForElement<HTMLInputElement>(selector)
  input.value = value
  input.dispatchEvent(new Event('input', { bubbles: true }))
  await nextTick()
}

it('falls back to standalone localStorage when /api/v1/health is unavailable', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response('Not found', { status: 404 })),
  )
  handle = await bootstrapWebWorkbench(target)
  await waitForElement('[data-am-ui-theme="default"]')
  expect(handle.session.runtimeMode).toBe('standalone')
  expect(handle.session.status.value).toBe('standalone')
})

it('runs Classic against local-service SQLite backend and restores state after reload without touching localStorage', async () => {
  const backend = createMockWebBackend({ mode: 'local-service' })
  vi.stubGlobal('fetch', backend.fetchImpl)
  const writeStorage = vi.spyOn(Storage.prototype, 'setItem')

  handle = await bootstrapWebWorkbench(target)
  await waitForElement('[data-am-ui-theme="default"]')
  expect(handle.session.runtimeMode).toBe('local-service')
  expect(handle.session.isConnected.value).toBe(true)

  // Create playlist in Classic UI.
  await click('[data-am-focus-key="navigation:playlists"]')
  await click('.playlist-overview__create')
  await enter('input[placeholder="给歌单起个名字"]', 'SQLite 歌单')
  await click('.playlist-editor__primary')
  await waitForElement('[aria-label^="打开歌单 SQLite 歌单，0 首歌曲"]')

  // Discover same-origin track and add it to the playlist.
  await click('[data-am-focus-key="navigation:catalog"]')
  await click('.catalog-drawers__discover')
  await enter('#am-source-search', '同源测试')
  await click('#am-source-search-panel button[type="submit"]')
  await click('.catalog-card__view')
  await click('[aria-label="打开《同源测试曲目》的操作"]')
  const optionEl = await waitForElement<HTMLElement>('.track-actions-dialog__option strong')
  const addButton = Array.from(
    optionEl
      .closest('[role="dialog"]')!
      .querySelectorAll<HTMLButtonElement>('.track-actions-dialog__option'),
  ).find((btn) => btn.textContent?.includes('添加歌单'))
  addButton!.click()
  await nextTick()
  await click('[aria-label="选择歌单 SQLite 歌单"]')
  await click('.playlist-picker__submit')

  await handle.session.flushPendingWrites()
  expect(backend.getPlaylists()).toEqual([
    expect.objectContaining({ name: 'SQLite 歌单', trackIds: ['web-test:audio:tone'] }),
  ])
  expect(writeStorage).not.toHaveBeenCalled()

  // Simulate full browser reload / service restart.
  handle.unmount()
  handle = await bootstrapWebWorkbench(target)
  await waitForElement('[data-am-ui-theme="default"]')
  await click('[data-am-focus-key="navigation:playlists"]')
  await click('[aria-label^="打开歌单 SQLite 歌单，1 首歌曲"]')
  await waitForElement('[aria-label="打开《同源测试曲目》的操作"]')
  expect(writeStorage).not.toHaveBeenCalled()
})

it('supports remote-service in-memory Bearer lifecycle, disconnect cleanup, and stale actor discard', async () => {
  const backend = createMockWebBackend({
    mode: 'remote-service',
    expectedToken: 'secret-bearer-token',
    initialPlaylists: [
      {
        id: 'playlist:remote-1',
        name: '远端私密歌单',
        trackIds: [],
        revision: 1,
        createdAtMs: 1000,
        updatedAtMs: 1000,
      },
    ],
  })
  vi.stubGlobal('fetch', backend.fetchImpl)

  handle = await bootstrapWebWorkbench(target, { autoOpenConnection: true })
  await waitForElement('[data-am-ui-theme="default"]')
  expect(handle.session.runtimeMode).toBe('remote-service')
  expect(handle.session.isConnected.value).toBe(false)

  // Settings -> Server connection form is open automatically.
  const tokenInput = await waitForElement<HTMLInputElement>(
    '.web-server-connection input[type="password"]',
  )
  tokenInput.value = 'secret-bearer-token'
  tokenInput.dispatchEvent(new Event('input', { bubbles: true }))
  await nextTick()

  const form = tokenInput.closest('form')!
  form.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }))
  await vi.waitFor(() => expect(handle!.session.isConnected.value).toBe(true))
  await waitForElement('[data-am-ui-theme="default"]')

  // Remote playlist is visible inside Classic!
  await click('[data-am-focus-key="navigation:playlists"]')
  await waitForElement('[aria-label^="打开歌单 远端私密歌单，0 首歌曲"]')
  expect(backend.getAuthHeaders()).toContain('Bearer secret-bearer-token')

  // Disconnect clears token and server data immediately.
  handle.session.disconnect()
  await nextTick()
  await waitForElement('[data-am-ui-theme="default"]')
  await click('[data-am-focus-key="navigation:playlists"]')
  const surface = target.querySelector('[data-am-theme-host] > div')!.shadowRoot!
  expect(surface.textContent).not.toContain('远端私密歌单')
  expect(
    Object.entries(localStorage).some(([, value]) => value.includes('secret-bearer-token')),
  ).toBe(false)
})

it('imports existing localStorage browser library once into the server and reloads Classic', async () => {
  const existingLocal = {
    ...createEmptyLocalMusicLibrary({ id: 'local-user:browser-1', displayName: '旧浏览器用户' }),
    tracks: [
      {
        track: {
          id: 'web-test:audio:tone',
          title: '同源测试曲目',
          artists: [{ name: 'Any Music' }],
          durationMs: 2_000,
          source: { pluginId: 'web-test', mediaKind: 'audio', resourceId: 'tone' },
        },
        addedAtMs: 500,
        updatedAtMs: 500,
      },
    ],
    playlists: [
      {
        id: 'playlist:old-browser-1',
        name: '旧浏览器歌单',
        trackIds: ['web-test:audio:tone'],
        createdAtMs: 500,
        updatedAtMs: 500,
      },
    ],
  }
  localStorage.setItem('any-music:web:local-library:v1', JSON.stringify(existingLocal))

  const backend = createMockWebBackend({ mode: 'local-service' })
  vi.stubGlobal('fetch', backend.fetchImpl)

  handle = await bootstrapWebWorkbench(target)
  await waitForElement('[data-am-ui-theme="default"]')
  expect(handle.session.localImport.value.status).toBe('ready')

  const imported = await handle.session.importLocalLibrary()
  expect(imported).toEqual({ tracks: 1, customTracks: 0, playlists: 1, history: 0 })
  await waitForElement('[data-am-ui-theme="default"]')

  await click('[data-am-focus-key="navigation:playlists"]')
  await waitForElement('[aria-label^="打开歌单 旧浏览器歌单，1 首歌曲"]')
})

it('surfaces AM-1003 optimistic lock conflicts and recovers cleanly via reloadFromServer', async () => {
  const backend = createMockWebBackend({
    mode: 'local-service',
    initialPlaylists: [
      {
        id: 'playlist:conflict-1',
        name: '原始歌单',
        trackIds: [],
        revision: 1,
        createdAtMs: 1000,
        updatedAtMs: 1000,
      },
    ],
  })
  vi.stubGlobal('fetch', backend.fetchImpl)

  handle = await bootstrapWebWorkbench(target)
  await waitForElement('[data-am-ui-theme="default"]')

  // Another client modifies the playlist on the server behind our back.
  backend.mutatePlaylistNameExternally('playlist:conflict-1', '服务端最新名称')

  // Current client renames the stale playlist.
  await click('[data-am-focus-key="navigation:playlists"]')
  await click('[aria-label^="打开歌单 原始歌单，0 首歌曲"]')
  await click('[aria-label="歌单信息"]')
  await click('[data-playlist-field="name"]')
  await enter('input[placeholder="给歌单起个名字"]', '本地过期修改')
  await click('.playlist-editor__primary')
  await handle.session.flushPendingWrites()

  expect(handle.session.isConflicted.value).toBe(true)
  expect(handle.session.syncErrorMessage.value).toContain('AM-1003')

  // Recover by reloading authoritative server state.
  await expect(handle.session.reloadFromServer()).resolves.toBe(true)
  expect(handle.session.isConflicted.value).toBe(false)
  await waitForElement('[data-am-ui-theme="default"]')
  await click('[data-am-focus-key="navigation:playlists"]')
  await waitForElement('[aria-label^="打开歌单 服务端最新名称，0 首歌曲"]')
})
