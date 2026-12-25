import { AppError, MusicSourceError, type Track } from '@any-music/core'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { createWebApiClient } from '../../src/api/client'
import type { ServerReadOnlySourceDescriptor } from '../../src/api/sources'
import {
  createHttpServerSourceGatewayPort,
  createServerReadOnlySourcePlugin,
} from '../../src/features/music-sources/server-source-gateway'

const DEMO_DESCRIPTOR: ServerReadOnlySourceDescriptor = {
  id: 'public-demo',
  name: '受控只读公开源',
  description: '只读服务端音乐源网关测试契约',
  capabilities: {
    search: true,
    resolveMedia: true,
  },
  budget: {
    maxQueryUtf16: 64,
    maxPageSize: 10,
    maxPageNumber: 2,
    maxResponseBytes: 64 * 1024,
    requestTimeoutMs: 5_000,
  },
}

const DEMO_TRACK: Track = {
  id: 'public-demo:audio:song-1',
  title: '网关测试曲目',
  artists: [{ name: 'Synthetic Artist' }],
  durationMs: 120_000,
  source: {
    pluginId: 'public-demo',
    mediaKind: 'audio',
    resourceId: 'song-1',
  },
}

beforeEach(() => {
  vi.stubGlobal('isSecureContext', true)
})

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('server read-only source gateway contract', () => {
  it('discovers sources, enforces bounded search pagination, and resolves ephemeral media URLs', async () => {
    const receivedBodies: unknown[] = []
    const fetchMock = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const url = new URL(String(input))
      const method = init?.method ?? 'GET'
      const body = typeof init?.body === 'string' ? JSON.parse(init.body) : undefined
      if (body) receivedBodies.push(body)

      if (method === 'GET' && url.pathname.endsWith('/api/v1/sources')) {
        return Response.json({ sources: [DEMO_DESCRIPTOR] })
      }
      if (method === 'POST' && url.pathname.endsWith('/api/v1/sources/public-demo/search')) {
        return Response.json({
          items: [
            {
              ...DEMO_TRACK,
              id: `public-demo:audio:song-${body.page}`,
              source: { ...DEMO_TRACK.source, resourceId: `song-${body.page}` },
            },
          ],
          pageNumber: body.page,
          pageSize: body.pageSize,
          total: 3,
          hasMore: body.page < 3,
        })
      }
      if (method === 'POST' && url.pathname.endsWith('/api/v1/sources/public-demo/resolve')) {
        return Response.json({
          media: {
            url: `https://cdn.example.test/audio/${body.resourceId}/${body.qualityId ?? 'high'}.mp3`,
            backupUrls: [],
            mimeType: 'audio/mpeg',
            quality: { id: body.qualityId ?? 'high', label: '320k', rank: 2, bitrate: 320_000 },
            availableQualities: [
              { id: 'high', label: '320k', rank: 2, bitrate: 320_000 },
              { id: 'std', label: '128k', rank: 1, bitrate: 128_000 },
            ],
            durationMs: 120_000,
            loadingStrategy: 'range',
          },
        })
      }
      throw new Error(`Unexpected call: ${method} ${url.pathname}`)
    })
    vi.stubGlobal('fetch', fetchMock)

    const client = createWebApiClient({
      baseUrl: 'https://example.test/music/',
      getToken: () => 'gw-token',
    })
    const port = createHttpServerSourceGatewayPort(client)
    const descriptors = await port.listSources()
    expect(descriptors).toHaveLength(1)

    const plugin = createServerReadOnlySourcePlugin(descriptors[0]!, port)
    expect(plugin.descriptor.capabilities).toEqual({
      search: true,
      importUrl: false,
      session: false,
    })
    expect(await plugin.getSession()).toEqual({ status: 'not-required' })
    expect(plugin.getLoginUrl()).toBeUndefined()
    expect(() => plugin.validateImportUrl('https://example.test/track/1')).toThrow(MusicSourceError)

    // Requested pageSize (99) is clamped to descriptor budget (10), and stops at maxPageNumber (2).
    const listing = plugin.search({ query: 'piano', pageSize: 99 })
    const pages = []
    for await (const page of listing.pages()) {
      pages.push(page)
    }
    expect(pages).toHaveLength(2)
    expect(pages[0]!.pageSize).toBe(10)
    expect(pages[1]!.hasMore).toBe(false)
    expect(receivedBodies[0]).toEqual({ query: 'piano', page: 1, pageSize: 10 })

    // Media resolution returns ephemeral remote-url descriptor and rejects foreign plugin tracks.
    const media = await plugin.resolveMedia(DEMO_TRACK, { qualityId: 'std' })
    expect(media).toMatchObject({
      type: 'remote-url',
      url: 'https://cdn.example.test/audio/song-1/std.mp3',
      mimeType: 'audio/mpeg',
      loadingStrategy: 'range',
      quality: { id: 'std' },
    })

    await expect(
      plugin.resolveMedia({
        ...DEMO_TRACK,
        source: { pluginId: 'other-source', mediaKind: 'audio', resourceId: 'x' },
      }),
    ).rejects.toMatchObject({ code: 'not-found' })
  })

  it('propagates cancellation to AbortSignal during search and resolveMedia', async () => {
    let abortedCount = 0
    const fetchMock = vi.fn((_input: string | URL | Request, init?: RequestInit) => {
      return new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener('abort', () => {
          abortedCount += 1
          reject(new DOMException('Aborted', 'AbortError'))
        })
      })
    })
    vi.stubGlobal('fetch', fetchMock)

    const client = createWebApiClient({ baseUrl: 'https://example.test/music/' })
    const port = createHttpServerSourceGatewayPort(client)
    const plugin = createServerReadOnlySourcePlugin(DEMO_DESCRIPTOR, port)

    const listeners = new Set<() => void>()
    let cancelled = false
    const cancellation = {
      isCancelled: () => cancelled,
      subscribe(listener: () => void) {
        listeners.add(listener)
        return () => listeners.delete(listener)
      },
    }

    const resolvePromise = plugin.resolveMedia(DEMO_TRACK, { cancellation })
    cancelled = true
    for (const listener of listeners) listener()

    await expect(resolvePromise).rejects.toBeInstanceOf(AppError)
    await expect(resolvePromise).rejects.toMatchObject({ code: 'operation-cancelled' })
    expect(abortedCount).toBe(1)
  })
})
