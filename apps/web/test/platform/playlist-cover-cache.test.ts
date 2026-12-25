import { AppError } from '@any-music/core'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { createWebApiClient } from '../../src/api/client'
import {
  createServerPlaylistCoverCache,
  createWebStandalonePlaylistCoverCache,
} from '../../src/platform/playlist-cover-cache'

// Minimal valid JPEG header bytes encoded in base64: FF D8 FF E0 00 10 4A 46 49 46 FF D9
const SAMPLE_JPEG_BYTES = new Uint8Array([
  0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0xff, 0xd9,
])
const SAMPLE_JPEG_DATA_URL = `data:image/jpeg;base64,${btoa(String.fromCharCode(...SAMPLE_JPEG_BYTES))}`
const COVER_ID_1 = 'playlist-cover:11111111-2222-4333-8444-555555555555'
const COVER_ID_2 = 'playlist-cover:66666666-7777-4888-8999-aaaaaaaaaaaa'

beforeEach(() => {
  vi.stubGlobal('isSecureContext', true)
})

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('createServerPlaylistCoverCache', () => {
  it('uploads raw image bytes, caches revocable Object URLs, retains, removes, and revokes on dispose', async () => {
    const stored = new Map<string, { bytes: Uint8Array; mimeType: string }>()
    let nextId = COVER_ID_1
    const createdUrls: string[] = []
    const revokedUrls: string[] = []

    const createObjectURL = vi.fn(() => {
      const url = `blob:https://example.test/cover-${createdUrls.length + 1}`
      createdUrls.push(url)
      return url
    })
    const revokeObjectURL = vi.fn((url: string) => {
      revokedUrls.push(url)
    })
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }))

    const fetchMock = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const url = new URL(String(input))
      const method = init?.method ?? 'GET'
      const headers = new Headers(init?.headers)
      expect(headers.get('Authorization')).toBe('Bearer cover-token')

      if (method === 'POST' && url.pathname.endsWith('/api/v1/covers')) {
        expect(headers.get('Content-Type')).toBe('image/jpeg')
        const body = new Uint8Array(init?.body as ArrayBuffer)
        expect(Array.from(body)).toEqual(Array.from(SAMPLE_JPEG_BYTES))
        const coverId = nextId
        nextId = COVER_ID_2
        stored.set(coverId, { bytes: body, mimeType: 'image/jpeg' })
        return Response.json(
          {
            cover: {
              coverId,
              mimeType: 'image/jpeg',
              sizeBytes: body.byteLength,
              sha256: 'a'.repeat(64),
              createdAtMs: 1_000,
            },
          },
          { status: 201 },
        )
      }

      if (method === 'GET' && url.pathname.includes('/api/v1/covers/')) {
        const id = decodeURIComponent(url.pathname.split('/').pop()!)
        const entry = stored.get(id)
        if (!entry) {
          return Response.json(
            {
              error: {
                code: 'not-found',
                statusCode: 'AM-1004',
                category: 'common',
                message: '不存在',
                severity: 'warning',
                isRetryable: false,
              },
            },
            { status: 404 },
          )
        }
        return new Response(entry.bytes.slice().buffer, {
          status: 200,
          headers: { 'Content-Type': entry.mimeType, ETag: '"sha256-test"' },
        })
      }

      if (method === 'POST' && url.pathname.endsWith('/api/v1/covers/retain')) {
        const payload = JSON.parse(String(init?.body)) as { coverIds: string[] }
        const keep = new Set(payload.coverIds)
        let removedCount = 0
        for (const id of stored.keys()) {
          if (!keep.has(id)) {
            stored.delete(id)
            removedCount += 1
          }
        }
        return Response.json({ removedCount })
      }

      if (method === 'DELETE' && url.pathname.includes('/api/v1/covers/')) {
        const id = decodeURIComponent(url.pathname.split('/').pop()!)
        stored.delete(id)
        return Response.json({ deletedCoverId: id })
      }

      throw new Error(`Unexpected request: ${method} ${url.pathname}`)
    })
    vi.stubGlobal('fetch', fetchMock)

    const client = createWebApiClient({
      baseUrl: 'https://example.test/music/',
      getToken: () => 'cover-token',
    })
    const cache = createServerPlaylistCoverCache(client)

    // Upload cover 1 & cover 2.
    const id1 = await cache.put(SAMPLE_JPEG_DATA_URL)
    expect(id1).toBe(COVER_ID_1)
    const id2 = await cache.put(SAMPLE_JPEG_DATA_URL)
    expect(id2).toBe(COVER_ID_2)

    // Reading cached id1 does not re-fetch; reading uncached missing id returns undefined.
    const cachedUrl1 = await cache.read(id1)
    expect(cachedUrl1).toBe(createdUrls[0])
    expect(await cache.read('playlist-cover:99999999-9999-4999-8999-999999999999')).toBeUndefined()

    // Retain keeps only id1; local Object URL for id2 is revoked and server deletes id2.
    await cache.retain([id1])
    expect(revokedUrls).toContain(createdUrls[1])
    expect(stored.has(id1)).toBe(true)
    expect(stored.has(id2)).toBe(false)

    // Fresh cache instance fetches id1 over HTTP and deduplicates concurrent reads.
    const secondCache = createServerPlaylistCoverCache(client)
    const [fetchedA, fetchedB] = await Promise.all([secondCache.read(id1), secondCache.read(id1)])
    expect(fetchedA).toBe(fetchedB)
    expect(fetchedA).toMatch(/^blob:/)

    // Remove deletes from server and revokes local Object URL.
    await secondCache.remove(id1)
    expect(stored.has(id1)).toBe(false)

    await cache.dispose()
    await secondCache.dispose()
    expect(revokedUrls).toContain(createdUrls[0])
    await expect(cache.put(SAMPLE_JPEG_DATA_URL)).rejects.toMatchObject({
      code: 'storage-write-failed',
    })
  })

  it('rejects unsupported data URLs and aborts in-flight cover fetches on dispose', async () => {
    let observedAbort = false
    const fetchMock = vi.fn((_input: string | URL | Request, init?: RequestInit) => {
      return new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener('abort', () => {
          observedAbort = true
          reject(new DOMException('Aborted', 'AbortError'))
        })
      })
    })
    vi.stubGlobal('fetch', fetchMock)

    const client = createWebApiClient({ baseUrl: 'https://example.test/music/' })
    const cache = createServerPlaylistCoverCache(client)

    await expect(cache.put('data:image/svg+xml;base64,PHN2Zz4=')).rejects.toBeInstanceOf(AppError)
    expect(fetchMock).not.toHaveBeenCalled()

    const pendingRead = cache.read(COVER_ID_1)
    await cache.dispose()
    await expect(pendingRead).rejects.toMatchObject({ code: 'operation-cancelled' })
    expect(observedAbort).toBe(true)
  })
})

describe('createWebStandalonePlaylistCoverCache', () => {
  it('stores, reads, retains, and removes JPEG covers without writing to localStorage', async () => {
    const setItem = vi.spyOn(Storage.prototype, 'setItem')
    const cache = createWebStandalonePlaylistCoverCache()

    const id = await cache.put(SAMPLE_JPEG_DATA_URL)
    expect(id).toMatch(/^playlist-cover:[a-f0-9-]{36}$/)
    expect(await cache.read(id)).toBe(SAMPLE_JPEG_DATA_URL)

    await cache.retain([id])
    expect(await cache.read(id)).toBe(SAMPLE_JPEG_DATA_URL)

    await cache.remove(id)
    expect(await cache.read(id)).toBeUndefined()
    expect(setItem).not.toHaveBeenCalled()

    await cache.dispose()
  })
})
