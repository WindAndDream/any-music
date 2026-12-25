import { createEmptyLocalMusicLibrary } from '@any-music/core'
import type { LocalMusicLibrarySnapshot, Track } from '@any-music/core'
import { LOCAL_MUSIC_LIBRARY_STORAGE_KEY } from '@any-music/music-workbench/storage'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

import { createWebApiClient } from '../../src/api/client'
import type { ServerLibrarySnapshot } from '../../src/api/library'
import { createServerStorageBridge } from '../../src/platform/server-storage-bridge'

const trackA: Track = {
  id: 'web-test:audio:tone',
  title: '同源测试曲目',
  artists: [{ name: 'Any Music' }],
  durationMs: 2_000,
  source: { pluginId: 'web-test', mediaKind: 'audio', resourceId: 'tone' },
}

const trackB: Track = {
  id: 'web-test:audio:high-tone',
  title: '同源测试曲目（高音）',
  artists: [{ name: 'Any Music' }],
  durationMs: 2_000,
  source: { pluginId: 'web-test', mediaKind: 'audio', resourceId: 'high-tone' },
}

function emptyServerSnapshot(): ServerLibrarySnapshot {
  return {
    schemaVersion: 6,
    revision: 1,
    profile: { id: 'web-local', displayName: '本地用户' },
    settings: { historyLimit: 200 },
    tracks: [],
    playlists: [],
    history: [],
    customTracks: [],
  }
}

beforeEach(() => {
  vi.stubGlobal('isSecureContext', true)
})

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('hydrates library + namespaces and serializes full mutations with server ID mapping', async () => {
  const calls: Array<{ method: string; path: string; body?: unknown; ifMatch?: string | null }> = []
  let libraryRevision = 1
  const playlistRevisions = new Map<string, number>()

  const fetchMock = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
    const url = new URL(String(input))
    const path = url.pathname.replace(/^\/music/, '')
    const method = init?.method ?? 'GET'
    const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined
    const headers = new Headers(init?.headers)
    calls.push({ method, path, body, ifMatch: headers.get('If-Match') })

    if (method === 'GET' && path === '/api/v1/library') {
      return Response.json(emptyServerSnapshot())
    }
    if (method === 'GET' && path === '/api/v1/namespaces/workbench') {
      return Response.json({
        namespace: 'workbench',
        entries: [
          {
            key: 'app-shell:v1',
            value: { schemaVersion: 1, theme: 'dark' },
            revision: 2,
            updatedAtMs: 10,
          },
        ],
      })
    }
    if (method === 'PATCH' && path === '/api/v1/library/settings') {
      libraryRevision += 1
      return Response.json({
        profile: { id: 'web-local', displayName: body.displayName ?? '本地用户' },
        settings: { historyLimit: body.historyLimit ?? 200 },
        libraryRevision,
      })
    }
    if (method === 'PUT' && path.startsWith('/api/v1/library/tracks/')) {
      libraryRevision += 1
      return Response.json({
        track: { ...body, addedAtMs: body.addedAtMs ?? 100, updatedAtMs: 100 },
        libraryRevision,
      })
    }
    if (method === 'DELETE' && path.startsWith('/api/v1/library/tracks/')) {
      libraryRevision += 1
      return Response.json({
        deletedTrackId: decodeURIComponent(path.split('/').pop()!),
        libraryRevision,
      })
    }
    if (method === 'POST' && path === '/api/v1/playlists') {
      libraryRevision += 1
      const id = 'playlist:server-1'
      playlistRevisions.set(id, 1)
      return Response.json(
        {
          playlist: {
            id,
            name: body.name,
            description: body.description || undefined,
            createdAtMs: 100,
          },
        },
        { status: 201 },
      )
    }
    if (method === 'PATCH' && path === '/api/v1/playlists/playlist%3Aserver-1') {
      const nextRev = (playlistRevisions.get('playlist:server-1') ?? 1) + 1
      playlistRevisions.set('playlist:server-1', nextRev)
      libraryRevision += 1
      return Response.json({
        playlist: {
          id: 'playlist:server-1',
          name: body.name ?? '歌单',
          description: body.description ?? undefined,
          coverId: body.coverId ?? undefined,
          trackIds: [],
          revision: nextRev,
          createdAtMs: 100,
          updatedAtMs: 200,
        },
        libraryRevision,
      })
    }
    if (method === 'PUT' && path === '/api/v1/playlists/playlist%3Aserver-1/tracks') {
      const nextRev = (playlistRevisions.get('playlist:server-1') ?? 1) + 1
      playlistRevisions.set('playlist:server-1', nextRev)
      libraryRevision += 1
      return Response.json({
        playlist: {
          id: 'playlist:server-1',
          name: '新名称',
          trackIds: body.trackIds,
          revision: nextRev,
          createdAtMs: 100,
          updatedAtMs: 250,
        },
        libraryRevision,
      })
    }
    if (method === 'DELETE' && path === '/api/v1/playlists/playlist%3Aserver-1') {
      libraryRevision += 1
      return Response.json({ deletedId: 'playlist:server-1', libraryRevision })
    }
    if (method === 'PUT' && path.startsWith('/api/v1/library/history/')) {
      libraryRevision += 1
      return Response.json({
        entry: {
          ...body,
          id: body.id ?? 'history:1',
          trackId: decodeURIComponent(path.split('/').pop()!),
        },
        libraryRevision,
      })
    }
    if (method === 'DELETE' && path === '/api/v1/library/history') {
      libraryRevision += 1
      return Response.json({ cleared: 1, libraryRevision })
    }
    if (method === 'PUT' && path.startsWith('/api/v1/namespaces/workbench/')) {
      const key = decodeURIComponent(path.split('/').pop()!)
      return Response.json({
        namespace: 'workbench',
        key,
        value: body.value,
        revision: (body.expectedRevision ?? 0) + 1,
        updatedAtMs: 300,
      })
    }
    throw new Error(`Unexpected request: ${method} ${path}`)
  })
  vi.stubGlobal('fetch', fetchMock)

  const onSyncError = vi.fn()
  const bridge = createServerStorageBridge({
    client: createWebApiClient(),
    onSyncError,
  })

  await bridge.hydrate()
  expect(bridge.read('app-shell:v1')).toEqual({ schemaVersion: 1, theme: 'dark' })
  // Identical namespace write should be skipped.
  bridge.write('app-shell:v1', { schemaVersion: 1, theme: 'dark' })
  await bridge.flush()
  expect(calls.filter((c) => c.method === 'PUT' && c.path.includes('namespaces'))).toHaveLength(0)

  // Real namespace update carries expectedRevision: 2.
  bridge.write('app-shell:v1', { schemaVersion: 1, theme: 'light' })
  await bridge.flush()
  expect(calls.at(-1)).toMatchObject({
    method: 'PUT',
    path: '/api/v1/namespaces/workbench/app-shell%3Av1',
    body: { value: { schemaVersion: 1, theme: 'light' }, expectedRevision: 2 },
  })

  // Step 1: create client playlist, add tracks, update settings & history.
  const lib1: LocalMusicLibrarySnapshot = {
    ...createEmptyLocalMusicLibrary({ id: 'web-local', displayName: '听众甲' }),
    settings: { historyLimit: 120 },
    tracks: [
      { track: trackA, customTags: [], addedAtMs: 100, updatedAtMs: 100 },
      { track: trackB, customTags: [], favoritedAtMs: 101, addedAtMs: 100, updatedAtMs: 101 },
    ],
    playlists: [
      {
        id: 'playlist:client-temp',
        name: '初始歌单',
        trackIds: [trackA.id],
        createdAtMs: 100,
        updatedAtMs: 100,
      },
    ],
    history: [
      {
        id: 'history:1',
        trackId: trackA.id,
        startedAtMs: 100,
        updatedAtMs: 110,
        positionMs: 500,
        durationMs: 2000,
        completed: false,
        playCount: 1,
      },
    ],
    customTracks: [],
  }
  bridge.write(LOCAL_MUSIC_LIBRARY_STORAGE_KEY, lib1)
  await bridge.flush()

  // Verify client playlist ID was mapped to server ID for track replacement!
  expect(calls).toContainEqual(
    expect.objectContaining({
      method: 'PUT',
      path: '/api/v1/playlists/playlist%3Aserver-1/tracks',
      body: { trackIds: [trackA.id], expectedRevision: 1 },
    }),
  )

  // Step 2: rename client playlist, clear history, delete playlist & trackB.
  const lib2: LocalMusicLibrarySnapshot = {
    ...lib1,
    playlists: [
      {
        ...lib1.playlists[0]!,
        name: '新名称',
        trackIds: [trackA.id, trackB.id],
      },
    ],
  }
  bridge.write(LOCAL_MUSIC_LIBRARY_STORAGE_KEY, lib2)
  await bridge.flush()
  expect(calls).toContainEqual(
    expect.objectContaining({
      method: 'PATCH',
      path: '/api/v1/playlists/playlist%3Aserver-1',
      body: { name: '新名称', expectedRevision: 2 },
    }),
  )
  expect(calls).toContainEqual(
    expect.objectContaining({
      method: 'PUT',
      path: '/api/v1/playlists/playlist%3Aserver-1/tracks',
      body: { trackIds: [trackA.id, trackB.id], expectedRevision: 3 },
    }),
  )

  // Step 3: delete playlist, clear history, and delete trackB.
  const lib3: LocalMusicLibrarySnapshot = {
    ...lib2,
    playlists: [],
    history: [],
    tracks: [lib1.tracks[0]!],
  }
  bridge.write(LOCAL_MUSIC_LIBRARY_STORAGE_KEY, lib3)
  await bridge.flush()

  expect(calls).toContainEqual(
    expect.objectContaining({
      method: 'DELETE',
      path: '/api/v1/playlists/playlist%3Aserver-1',
      ifMatch: '"4"',
    }),
  )
  expect(calls).toContainEqual(
    expect.objectContaining({ method: 'DELETE', path: '/api/v1/library/history' }),
  )
  expect(calls).toContainEqual(
    expect.objectContaining({
      method: 'DELETE',
      path: '/api/v1/library/tracks/web-test%3Aaudio%3Ahigh-tone',
    }),
  )
  expect(onSyncError).not.toHaveBeenCalled()
})

it('flags conflict on 409 AM-1003 and pauses subsequent writes until reloaded', async () => {
  const fetchMock = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
    const path = new URL(String(input)).pathname.replace(/^\/music/, '')
    if (init?.method === 'GET' && path === '/api/v1/library') {
      return Response.json({
        ...emptyServerSnapshot(),
        playlists: [
          {
            id: 'playlist:p1',
            name: '旧名称',
            trackIds: [],
            revision: 3,
            createdAtMs: 100,
            updatedAtMs: 100,
          },
        ],
      })
    }
    if (init?.method === 'GET' && path === '/api/v1/namespaces/workbench') {
      return Response.json({ namespace: 'workbench', entries: [] })
    }
    if (init?.method === 'PATCH') {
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
    throw new Error(`Unexpected: ${init?.method} ${path}`)
  })
  vi.stubGlobal('fetch', fetchMock)

  const onSyncError = vi.fn()
  const bridge = createServerStorageBridge({
    client: createWebApiClient(),
    onSyncError,
  })
  await bridge.hydrate()

  const snapshot = bridge.read<LocalMusicLibrarySnapshot>(LOCAL_MUSIC_LIBRARY_STORAGE_KEY)!
  bridge.write(LOCAL_MUSIC_LIBRARY_STORAGE_KEY, {
    ...snapshot,
    playlists: [{ ...snapshot.playlists[0]!, name: '冲突名称' }],
  })
  await bridge.flush()

  expect(bridge.isConflicted()).toBe(true)
  expect(onSyncError).toHaveBeenCalledWith(
    expect.objectContaining({ code: 'conflict', statusCode: 'AM-1003' }),
  )

  const callCountAfterConflict = fetchMock.mock.calls.length
  bridge.write('app-shell:v1', { schemaVersion: 1, theme: 'dark' })
  await bridge.flush()
  expect(fetchMock.mock.calls.length).toBe(callCountAfterConflict)
})

it('aborts in-flight writes on dispose and ignores subsequent writes', async () => {
  let aborted = false
  const fetchMock = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
    const path = new URL(String(input)).pathname.replace(/^\/music/, '')
    if (init?.method === 'GET' && path === '/api/v1/library') {
      return Response.json(emptyServerSnapshot())
    }
    if (init?.method === 'GET' && path === '/api/v1/namespaces/workbench') {
      return Response.json({ namespace: 'workbench', entries: [] })
    }
    return new Promise<Response>((_resolve, reject) => {
      init?.signal?.addEventListener(
        'abort',
        () => {
          aborted = true
          reject(new DOMException('Aborted', 'AbortError'))
        },
        { once: true },
      )
    })
  })
  vi.stubGlobal('fetch', fetchMock)

  const onSyncError = vi.fn()
  const bridge = createServerStorageBridge({
    client: createWebApiClient(),
    onSyncError,
  })
  await bridge.hydrate()

  bridge.write('app-shell:v1', { schemaVersion: 1, theme: 'dark' })
  await vi.waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(3))
  bridge.dispose()
  await bridge.flush()

  expect(aborted).toBe(true)
  expect(onSyncError).not.toHaveBeenCalled()
  bridge.write('app-shell:v1', { schemaVersion: 1, theme: 'light' })
  await bridge.flush()
  expect(fetchMock).toHaveBeenCalledTimes(3)
})
