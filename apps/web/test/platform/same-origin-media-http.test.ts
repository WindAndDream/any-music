import { afterEach, expect, it, vi } from 'vitest'

import { createSameOriginMediaHttp } from '../../src/platform/same-origin-media-http'

const mediaUrl = new URL('https://example.test/music/test-track.wav')
const highToneUrl = new URL('test-high-tone.wav', mediaUrl)
const http = createSameOriginMediaHttp([mediaUrl, highToneUrl], mediaUrl.origin)

afterEach(() => vi.unstubAllGlobals())

it('allows byte ranges against the published assets and refuses other URLs before fetching', async () => {
  const fetch = vi.fn(
    async () =>
      new Response(new Uint8Array([82, 73]), {
        status: 206,
        headers: { 'Content-Range': 'bytes 0-1/64044' },
      }),
  )
  vi.stubGlobal('fetch', fetch)
  const headers = { Range: 'bytes=0-1' }
  await expect(
    http.request({ url: mediaUrl.href, headers, responseType: 'bytes' }),
  ).resolves.toMatchObject({
    status: 206,
    headers: 'content-range: bytes 0-1/64044',
    body: new Uint8Array([82, 73]),
  })
  expect(fetch).toHaveBeenCalledWith(
    mediaUrl.href,
    expect.objectContaining({
      mode: 'same-origin',
      redirect: 'error',
      headers,
    }),
  )
  await expect(http.request({ url: highToneUrl.href, headers })).resolves.toMatchObject({
    status: 206,
  })
  expect(fetch).toHaveBeenLastCalledWith(highToneUrl.href, expect.objectContaining({ headers }))
  await expect(http.request({ url: 'https://example.org/test-track.wav' })).rejects.toMatchObject({
    code: 'access-denied',
  })
  await expect(http.request({ url: new URL('../other.wav', mediaUrl).href })).rejects.toMatchObject(
    {
      code: 'access-denied',
    },
  )
  expect(fetch).toHaveBeenCalledTimes(2)
})

it('rejects a cancelled read before sending and aborts a body that exceeds its byte limit', async () => {
  const fetch = vi.fn(async () => new Response(new Uint8Array([82, 73])))
  vi.stubGlobal('fetch', fetch)
  const unsubscribe = vi.fn()
  await expect(
    http.request({
      url: mediaUrl.href,
      cancellation: { isCancelled: () => true, subscribe: () => unsubscribe },
    }),
  ).rejects.toMatchObject({ code: 'request-aborted' })
  expect(fetch).not.toHaveBeenCalled()
  expect(unsubscribe).toHaveBeenCalledOnce()
  await expect(http.request({ url: mediaUrl.href, maxResponseBytes: 1 })).rejects.toMatchObject({
    code: 'invalid-response',
  })
  expect(fetch).toHaveBeenCalledOnce()
})

it('cancels an in-flight request and lets the next read proceed', async () => {
  const cancellation = new AbortController()
  const fetch = vi.fn<typeof globalThis.fetch>()
  fetch.mockImplementationOnce(async (_url, options) => {
    const signal = options!.signal!
    return new Promise((_resolve, reject) => {
      signal.addEventListener('abort', () => reject(signal.reason), { once: true })
    })
  })
  fetch.mockResolvedValueOnce(new Response(new Uint8Array([82, 73])))
  vi.stubGlobal('fetch', fetch)
  const request = http.request({
    url: mediaUrl.href,
    cancellation: {
      isCancelled: () => cancellation.signal.aborted,
      subscribe(listener) {
        cancellation.signal.addEventListener('abort', listener, { once: true })
        return () => cancellation.signal.removeEventListener('abort', listener)
      },
    },
  })
  cancellation.abort()
  await expect(request).rejects.toMatchObject({ code: 'request-aborted' })
  await expect(http.request({ url: mediaUrl.href, responseType: 'bytes' })).resolves.toMatchObject({
    body: new Uint8Array([82, 73]),
  })
  expect(fetch).toHaveBeenCalledTimes(2)
})
