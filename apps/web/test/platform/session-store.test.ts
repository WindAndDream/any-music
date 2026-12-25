import { afterEach, beforeEach, expect, it, vi } from 'vitest'

import { createWebSessionStore } from '../../src/platform/session-store'

beforeEach(() => {
  vi.stubGlobal('isSecureContext', true)
})

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('aborts pending connect on disconnect and discards stale responses from previous actor', async () => {
  let resolveFirst!: (response: Response) => void
  const firstPending = new Promise<Response>((resolve) => {
    resolveFirst = resolve
  })

  const fetchMock = vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
    const path = new URL(String(input)).pathname.replace(/^\/music/, '')
    const auth = new Headers(init?.headers).get('Authorization')
    if (auth === 'Bearer first-token' && path === '/api/v1/library') {
      return firstPending
    }
    if (path === '/api/v1/library') {
      return Response.json({
        schemaVersion: 6,
        revision: 2,
        profile: { id: 'user-2', displayName: 'Second User' },
        settings: { historyLimit: 200 },
        tracks: [],
        playlists: [],
        history: [],
        customTracks: [],
      })
    }
    if (path === '/api/v1/namespaces/workbench') {
      return Response.json({ namespace: 'workbench', entries: [] })
    }
    throw new Error(`Unexpected: ${path}`)
  })
  vi.stubGlobal('fetch', fetchMock)

  const activated = vi.fn()
  const session = createWebSessionStore({
    runtimeMode: 'remote-service',
    onStorageActivated: activated,
  })

  const firstAttempt = session.connect('first-token')
  await vi.waitFor(() => expect(fetchMock).toHaveBeenCalled())
  const firstSignal = fetchMock.mock.calls[0]?.[1]?.signal
  session.disconnect()
  expect(firstSignal?.aborted).toBe(true)

  const secondOk = await session.connect('second-token')
  expect(secondOk).toBe(true)
  expect(session.profileDisplayName.value).toBe('Second User')

  // Late resolution from the first actor must be ignored.
  resolveFirst(
    Response.json({
      schemaVersion: 6,
      revision: 99,
      profile: { id: 'user-1', displayName: 'Stale User' },
      settings: { historyLimit: 200 },
      tracks: [],
      playlists: [
        {
          id: 'playlist:stale',
          name: '迟到的旧歌单',
          trackIds: [],
          revision: 1,
          createdAtMs: 1,
          updatedAtMs: 1,
        },
      ],
      history: [],
      customTracks: [],
    }),
  )
  await expect(firstAttempt).resolves.toBe(false)
  expect(session.profileDisplayName.value).toBe('Second User')
  expect(session.libraryRevision.value).toBe(2)

  session.dispose()
})
