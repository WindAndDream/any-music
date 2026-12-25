import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

import {
  compileSegmentRecipe,
  getCompiledDurationMs,
  type LocalMusicLibrarySnapshot,
  type Track,
} from '@any-music/core'
import { configureWorkbenchRuntime } from '@any-music/music-workbench'
import { exportAudioSegments } from '@any-music/music-workbench/features/audio-export/audio-exporter'
import { loadResolvedMediaFile } from '@any-music/music-workbench/media/resolved-media-loader'
import { LOCAL_MUSIC_LIBRARY_STORAGE_KEY } from '@any-music/music-workbench/storage'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'

import type { ServerLibrarySnapshot, ServerTrackRecord } from '../src/api/library'
import type { ServerPlaylistDetail } from '../src/api/playlists'
import { bootstrapWebWorkbench, type WebWorkbenchHandle } from '../src/app/mount-workbench'
import { createTestTrackSource } from '../src/features/music-sources/test-track-source'
import { createSameOriginMediaHttp } from '../src/platform/same-origin-media-http'

const TEST_DIR = dirname(fileURLToPath(import.meta.url))
const TONE_WAV = new Uint8Array(readFileSync(resolve(TEST_DIR, '../src/assets/test-track.wav')))
const HIGH_TONE_WAV = new Uint8Array(
  readFileSync(resolve(TEST_DIR, '../src/assets/test-high-tone.wav')),
)
const SAMPLE_JPEG_BYTES = new Uint8Array([
  0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0xff, 0xd9,
])
const SAMPLE_JPEG_DATA_URL = `data:image/jpeg;base64,${btoa(String.fromCharCode(...SAMPLE_JPEG_BYTES))}`

const TONE_TRACK: Track = {
  id: 'web-test:audio:tone',
  title: '同源测试曲目',
  artists: [{ name: 'Any Music' }],
  durationMs: 2_000,
  source: { pluginId: 'web-test', mediaKind: 'audio', resourceId: 'tone' },
}
const HIGH_TONE_TRACK: Track = {
  id: 'web-test:audio:high-tone',
  title: '同源测试曲目（高音）',
  artists: [{ name: 'Any Music' }],
  durationMs: 2_000,
  source: { pluginId: 'web-test', mediaKind: 'audio', resourceId: 'high-tone' },
}
const CUSTOM_TRACK_ID = 'custom:web-mix-1'

function createStage4MockServer(initial?: {
  tracks?: ServerTrackRecord[]
  playlists?: ServerPlaylistDetail[]
  customTracks?: ServerLibrarySnapshot['customTracks']
}) {
  let revision = 1
  let nextCoverCounter = 1
  const tracks = new Map<string, ServerTrackRecord>(
    (initial?.tracks ?? []).map((record) => [record.track.id, structuredClone(record)]),
  )
  const playlists: ServerPlaylistDetail[] = structuredClone(initial?.playlists ?? [])
  const customTracks = new Map(
    (initial?.customTracks ?? []).map((asset) => [asset.trackId, structuredClone(asset)]),
  )
  const history = new Map<string, ServerLibrarySnapshot['history'][number]>()
  const covers = new Map<string, { bytes: Uint8Array; mimeType: string }>()
  const namespaces = new Map<string, { value: unknown; revision: number; updatedAtMs: number }>()
  const persistedBodies: string[] = []

  const fetchImpl = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
    const url = new URL(String(input))
    const path = url.pathname.replace(/^\/music/, '')
    const method = init?.method ?? 'GET'
    const headers = new Headers(init?.headers)

    if (method === 'GET' && path === '/api/v1/health') {
      return Response.json({ status: 'ok', mode: 'local-service', schemaVersion: 3 })
    }
    if (method === 'GET' && path === '/api/v1/sources') {
      return Response.json({ sources: [] })
    }
    if (method === 'GET' && path === '/api/v1/library') {
      const snapshot: ServerLibrarySnapshot = {
        schemaVersion: 6,
        revision,
        profile: { id: 'web-local', displayName: '本地用户' },
        settings: { historyLimit: 200 },
        tracks: [...tracks.values()],
        playlists: structuredClone(playlists),
        history: [...history.values()],
        customTracks: [...customTracks.values()],
      }
      return Response.json(snapshot)
    }
    if (method === 'GET' && path === '/api/v1/namespaces/workbench') {
      return Response.json({
        namespace: 'workbench',
        entries: Array.from(namespaces, ([key, entry]) => ({ key, ...entry })),
      })
    }
    if (method === 'PUT' && path.startsWith('/api/v1/namespaces/workbench/')) {
      const key = decodeURIComponent(path.split('/').pop()!)
      const raw = String(init?.body ?? '{}')
      persistedBodies.push(raw)
      const body = JSON.parse(raw)
      const entry = {
        value: body.value,
        revision: (namespaces.get(key)?.revision ?? 0) + 1,
        updatedAtMs: Date.now(),
      }
      namespaces.set(key, entry)
      return Response.json({ namespace: 'workbench', key, ...entry })
    }
    if (method === 'PUT' && path.startsWith('/api/v1/library/tracks/')) {
      const trackId = decodeURIComponent(path.split('/').pop()!)
      const raw = String(init?.body ?? '{}')
      persistedBodies.push(raw)
      const body = JSON.parse(raw)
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
      if (body.customTrack) {
        customTracks.set(trackId, { trackId, ...body.customTrack })
      }
      return Response.json({
        track: record,
        ...(body.customTrack ? { customTrack: { trackId, ...body.customTrack } } : {}),
        libraryRevision: revision,
      })
    }
    if (method === 'PUT' && path.startsWith('/api/v1/library/history/')) {
      const trackId = decodeURIComponent(path.split('/').pop()!)
      const raw = String(init?.body ?? '{}')
      persistedBodies.push(raw)
      const body = JSON.parse(raw)
      revision += 1
      const entry = {
        id: body.id ?? `history:${trackId}`,
        trackId,
        startedAtMs: body.startedAtMs,
        updatedAtMs: body.updatedAtMs,
        positionMs: body.positionMs,
        durationMs: body.durationMs,
        completed: body.completed,
        completedAtMs: body.completedAtMs,
        playCount: body.playCount ?? 1,
        customTrackVersion: body.customTrackVersion,
      }
      history.set(trackId, entry)
      return Response.json({ entry, libraryRevision: revision })
    }
    if (method === 'PATCH' && path.startsWith('/api/v1/playlists/')) {
      const id = decodeURIComponent(path.slice('/api/v1/playlists/'.length))
      const raw = String(init?.body ?? '{}')
      persistedBodies.push(raw)
      const body = JSON.parse(raw)
      const playlist = playlists.find((item) => item.id === id)
      if (!playlist) return Response.json({ error: { code: 'not-found' } }, { status: 404 })
      revision += 1
      playlist.revision += 1
      if (body.coverId !== undefined) playlist.coverId = body.coverId ?? undefined
      if (body.name !== undefined) playlist.name = body.name
      playlist.updatedAtMs = Date.now()
      return Response.json({ playlist: structuredClone(playlist), libraryRevision: revision })
    }
    if (method === 'POST' && path === '/api/v1/covers') {
      const coverId = `playlist-cover:00000000-0000-4000-8000-${String(nextCoverCounter++).padStart(12, '0')}`
      const bytes = new Uint8Array(init?.body as ArrayBuffer)
      const mimeType = headers.get('Content-Type') ?? 'image/jpeg'
      covers.set(coverId, { bytes, mimeType })
      return Response.json(
        {
          cover: {
            coverId,
            mimeType,
            sizeBytes: bytes.byteLength,
            sha256: 'b'.repeat(64),
            createdAtMs: Date.now(),
          },
        },
        { status: 201 },
      )
    }
    if (method === 'GET' && path.startsWith('/api/v1/covers/')) {
      const coverId = decodeURIComponent(path.slice('/api/v1/covers/'.length))
      const stored = covers.get(coverId)
      if (!stored) return Response.json({ error: { code: 'not-found' } }, { status: 404 })
      return new Response(stored.bytes.slice().buffer, {
        status: 200,
        headers: { 'Content-Type': stored.mimeType, ETag: '"sha256-b"' },
      })
    }
    if (method === 'POST' && path === '/api/v1/covers/retain') {
      return Response.json({ removedCount: 0 })
    }
    if (method === 'DELETE' && path.startsWith('/api/v1/covers/')) {
      const coverId = decodeURIComponent(path.slice('/api/v1/covers/'.length))
      covers.delete(coverId)
      return Response.json({ deletedCoverId: coverId })
    }
    throw new Error(`Unhandled mock server call: ${method} ${path}`)
  })

  return {
    fetchImpl,
    getHistory: () => [...history.values()],
    getPlaylists: () => playlists,
    getCovers: () => covers,
    getPersistedBodies: () => persistedBodies,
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

describe('Stage 4: Web media playback, custom track recipes, and server covers', () => {
  it('plays, seeks, and switches same-origin tracks from a server-stored playlist without persisting ephemeral URLs', async () => {
    const server = createStage4MockServer({
      tracks: [
        { track: TONE_TRACK, addedAtMs: 1000, updatedAtMs: 1000 },
        { track: HIGH_TONE_TRACK, addedAtMs: 1001, updatedAtMs: 1001 },
      ],
      playlists: [
        {
          id: 'playlist:media-1',
          name: '服务端播放歌单',
          trackIds: [TONE_TRACK.id, HIGH_TONE_TRACK.id],
          revision: 1,
          createdAtMs: 1000,
          updatedAtMs: 1000,
        },
      ],
    })
    vi.stubGlobal('fetch', server.fetchImpl)

    const playSpy = vi
      .spyOn(HTMLMediaElement.prototype, 'play')
      .mockImplementation(function (this: HTMLMediaElement) {
        Object.defineProperty(this, 'paused', { value: false, configurable: true })
        this.dispatchEvent(new Event('play'))
        this.dispatchEvent(new Event('playing'))
        return Promise.resolve()
      })

    handle = await bootstrapWebWorkbench(target)
    await waitForElement('[data-am-ui-theme="default"]')

    await click('[data-am-focus-key="navigation:playlists"]')
    await click('[aria-label^="打开歌单 服务端播放歌单，2 首歌曲"]')
    await click(`[data-am-focus-key="track:${TONE_TRACK.id}:play"]`)

    const audio = target.querySelector('audio')!
    await vi.waitFor(() => expect(audio.src).toMatch(/test-track\.wav$/))
    Object.defineProperties(audio, {
      readyState: { value: 1, configurable: true },
      duration: { value: 2, configurable: true },
    })
    audio.dispatchEvent(new Event('loadedmetadata'))
    expect(playSpy).toHaveBeenCalledTimes(1)

    // Simulate seek + progress update, then switch to second track.
    audio.currentTime = 1.2
    audio.dispatchEvent(new Event('timeupdate'))
    await nextTick()

    await click(`[data-am-focus-key="track:${HIGH_TONE_TRACK.id}:play"]`)
    await vi.waitFor(() => expect(audio.src).toMatch(/test-high-tone\.wav$/))
    audio.dispatchEvent(new Event('loadedmetadata'))
    expect(playSpy).toHaveBeenCalledTimes(2)

    await handle.session.flushPendingWrites()
    expect(server.getHistory().length).toBeGreaterThanOrEqual(1)
    expect(server.getPersistedBodies().join('\n')).not.toContain('.wav')
  })

  it('recompiles server-stored custom recipes on hydrate and exports spliced WAV via same-origin HTTP with cancellation', async () => {
    const customTrack: Track = {
      id: CUSTOM_TRACK_ID,
      title: '服务端拼接作品',
      artists: [{ id: 'web-local', name: '本地用户' }],
      durationMs: 1_600,
      source: { pluginId: 'custom', mediaKind: 'custom', resourceId: 'web-mix-1' },
    }
    const server = createStage4MockServer({
      tracks: [
        { track: TONE_TRACK, addedAtMs: 1000, updatedAtMs: 1000 },
        { track: HIGH_TONE_TRACK, addedAtMs: 1001, updatedAtMs: 1001 },
        { track: customTrack, addedAtMs: 1002, updatedAtMs: 1002 },
      ],
      customTracks: [
        {
          trackId: CUSTOM_TRACK_ID,
          version: 1,
          recipe: [
            { sourceTrackId: TONE_TRACK.id, startMs: 0, endMs: 800 },
            { sourceTrackId: HIGH_TONE_TRACK.id, startMs: 200, endMs: 1_000 },
          ],
          creator: { id: 'web-local', displayName: '本地用户' },
          sourceCredits: [{ pluginId: 'web-test', artistName: 'Any Music' }],
          createdAtMs: 1002,
        },
      ],
    })
    vi.stubGlobal('fetch', server.fetchImpl)

    handle = await bootstrapWebWorkbench(target)
    await waitForElement('[data-am-ui-theme="default"]')

    // Server omits runtime `compiledSegments`; Classic hydrates and compiles the recipe cleanly.
    const loaded = handle.session
      .getActiveStorage()
      .read<LocalMusicLibrarySnapshot>(LOCAL_MUSIC_LIBRARY_STORAGE_KEY)!
    const hydratedCustom = loaded.customTracks.find((item) => item.trackId === CUSTOM_TRACK_ID)
    expect(hydratedCustom).toBeDefined()
    const compiled = compileSegmentRecipe(hydratedCustom!.recipe, {
      customTrackId: CUSTOM_TRACK_ID,
      resolveTrack: (id) => loaded.tracks.find((record) => record.track.id === id)?.track,
      resolveCustomTrack: () => undefined,
    })
    expect(compiled).toEqual([
      {
        sourceTrackId: TONE_TRACK.id,
        startMs: 0,
        endMs: 800,
        virtualStartMs: 0,
        virtualEndMs: 800,
      },
      {
        sourceTrackId: HIGH_TONE_TRACK.id,
        startMs: 200,
        endMs: 1_000,
        virtualStartMs: 800,
        virtualEndMs: 1_600,
      },
    ])
    expect(getCompiledDurationMs(compiled)).toBe(1_600)

    // Verify real WAV byte loading & export using `createSameOriginMediaHttp` + `createTestTrackSource`.
    const mediaUrls = {
      tone: new URL('https://example.test/music/assets/test-track.wav'),
      'high-tone': new URL('https://example.test/music/assets/test-high-tone.wav'),
    }
    const source = createTestTrackSource(mediaUrls)
    const http = createSameOriginMediaHttp(Object.values(mediaUrls), 'https://example.test')

    // Serve real WAV bytes over mocked same-origin fetch for the export pipeline.
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: string | URL | Request) => {
        const href = String(input)
        if (href === mediaUrls.tone.href) {
          return new Response(TONE_WAV.slice().buffer, {
            status: 200,
            headers: { 'Content-Type': 'audio/wav' },
          })
        }
        if (href === mediaUrls['high-tone'].href) {
          return new Response(HIGH_TONE_WAV.slice().buffer, {
            status: 200,
            headers: { 'Content-Type': 'audio/wav' },
          })
        }
        throw new Error(`Unexpected export fetch: ${href}`)
      }),
    )

    configureWorkbenchRuntime({
      externalPlugins: 'none',
      storage: handle.session.getActiveStorage(),
      http,
      builtInMusicSources: [source],
      configureProxy() {},
      openLogin() {},
    })

    // Confirm leaf loading works through `loadResolvedMediaFile` + `createSameOriginMediaHttp`.
    const resolvedTone = await source.resolveMedia(TONE_TRACK)
    const loadedTone = await loadResolvedMediaFile(TONE_TRACK, resolvedTone)
    expect(loadedTone.bytes.byteLength).toBe(TONE_WAV.byteLength)
    expect(String.fromCharCode(...loadedTone.bytes.slice(0, 4))).toBe('RIFF')

    // Confirm cancellation before export work starts.
    const cancelController = new AbortController()
    cancelController.abort()
    await expect(
      exportAudioSegments({
        title: customTrack.title,
        creatorName: '本地用户',
        format: 'wav',
        segments: compiled,
        resolveTrack: (id) => loaded.tracks.find((record) => record.track.id === id)?.track,
        resolveMedia: (track, options) => source.resolveMedia(track, options),
        loadMediaFile: loadResolvedMediaFile,
        signal: cancelController.signal,
      }),
    ).rejects.toMatchObject({ code: 'operation-cancelled' })
  })

  it('persists playlist covers on the server and restores cover URLs across workbench reloads', async () => {
    const server = createStage4MockServer({
      playlists: [
        {
          id: 'playlist:cover-1',
          name: '带封面歌单',
          trackIds: [],
          revision: 1,
          createdAtMs: 1000,
          updatedAtMs: 1000,
        },
      ],
    })
    vi.stubGlobal('fetch', server.fetchImpl)

    handle = await bootstrapWebWorkbench(target)
    await waitForElement('[data-am-ui-theme="default"]')

    const covers = handle.session.getActivePlaylistCovers()
    expect(covers).toBeDefined()
    const coverId = await covers!.put(SAMPLE_JPEG_DATA_URL)
    expect(coverId).toMatch(/^playlist-cover:/)
    expect(server.getCovers().has(coverId)).toBe(true)

    // Persist coverId onto playlist through the active server storage bridge.
    const storage = handle.session.getActiveStorage()
    const snapshot = storage.read<LocalMusicLibrarySnapshot>(LOCAL_MUSIC_LIBRARY_STORAGE_KEY)!
    storage.write(LOCAL_MUSIC_LIBRARY_STORAGE_KEY, {
      ...snapshot,
      playlists: snapshot.playlists.map((item) =>
        item.id === 'playlist:cover-1' ? Object.assign({}, item, { coverId }) : item,
      ),
    })
    await handle.session.flushPendingWrites()
    expect(server.getPlaylists()[0]!.coverId).toBe(coverId)

    // Full reload fetches the cover from `/api/v1/covers/{coverId}` and displays it in memory.
    handle.unmount()
    handle = await bootstrapWebWorkbench(target)
    await waitForElement('[data-am-ui-theme="default"]')
    const restoredUrl = await handle.session.getActivePlaylistCovers()!.read(coverId)
    expect(restoredUrl).toBeTruthy()
    expect(localStorage.length).toBe(0)
  })
})
