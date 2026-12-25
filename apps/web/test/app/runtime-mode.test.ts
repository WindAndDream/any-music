import { afterEach, beforeEach, expect, it, vi } from 'vitest'

import { detectRuntimeMode } from '../../src/app/runtime-mode'

beforeEach(() => {
  vi.stubGlobal('isSecureContext', true)
})

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('detects local-service from /api/v1/health', async () => {
  const fetch = vi.fn<typeof globalThis.fetch>(async () =>
    Response.json({ status: 'ok', mode: 'local-service', schemaVersion: 2 }),
  )
  vi.stubGlobal('fetch', fetch)

  await expect(detectRuntimeMode()).resolves.toEqual({
    mode: 'local-service',
    schemaVersion: 2,
  })
  expect(String(fetch.mock.calls[0]?.[0])).toBe('https://example.test/music/api/v1/health')
})

it('detects remote-service from /api/v1/health', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => Response.json({ status: 'ok', mode: 'remote-service', schemaVersion: 2 })),
  )

  await expect(detectRuntimeMode()).resolves.toEqual({
    mode: 'remote-service',
    schemaVersion: 2,
  })
})

it('falls back to standalone when health is unavailable, non-JSON, invalid, or insecure', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response('<html>not found</html>', { status: 404 })),
  )
  await expect(detectRuntimeMode()).resolves.toEqual({ mode: 'standalone' })

  vi.stubGlobal(
    'fetch',
    vi.fn(async () => Response.json({ status: 'ok', mode: 'unknown', schemaVersion: 2 })),
  )
  await expect(detectRuntimeMode()).resolves.toEqual({ mode: 'standalone' })

  vi.stubGlobal(
    'fetch',
    vi.fn(async () => {
      throw new TypeError('network down')
    }),
  )
  await expect(detectRuntimeMode()).resolves.toEqual({ mode: 'standalone' })

  vi.stubGlobal('isSecureContext', false)
  const fetch = vi.fn()
  vi.stubGlobal('fetch', fetch)
  await expect(detectRuntimeMode()).resolves.toEqual({ mode: 'standalone' })
  expect(fetch).not.toHaveBeenCalled()
})
