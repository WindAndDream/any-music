import { AppError, normalizeAppError } from '@any-music/core'
import type { HttpClient } from '@any-music/core'

const MAX_TEST_MEDIA_BYTES = 128 * 1024

/** The browser owns transport for assets published with this build. */
export function createSameOriginMediaHttp(mediaUrls: readonly URL[], origin: string): HttpClient {
  const allowedUrls = new Set(
    mediaUrls.map((url) => {
      if (url.origin !== origin || !['https:', 'http:'].includes(url.protocol))
        throw new AppError('access-denied', 'Web 测试曲目必须与应用同源。')
      return url.href
    }),
  )

  return {
    async request(request) {
      if (!allowedUrls.has(request.url) || (request.method && request.method !== 'GET'))
        throw new AppError('access-denied', '此 Web 入口只读取随应用发布的测试曲目。')

      const controller = new AbortController()
      const cancel = () => controller.abort(new AppError('request-aborted'))
      const unsubscribe = request.cancellation?.subscribe(cancel)
      if (request.cancellation?.isCancelled()) cancel()
      const timeout = setTimeout(
        () => controller.abort(new AppError('request-timeout')),
        request.timeoutMs ?? 15_000,
      )

      try {
        controller.signal.throwIfAborted()
        const response = await fetch(request.url, {
          mode: 'same-origin',
          redirect: 'error',
          credentials: request.credentials ?? 'same-origin',
          headers: request.headers,
          signal: controller.signal,
        })
        const limit = Math.min(
          request.maxResponseBytes ?? MAX_TEST_MEDIA_BYTES,
          MAX_TEST_MEDIA_BYTES,
        )
        const bytes = await readBoundedBody(response, limit, controller)
        controller.signal.throwIfAborted()
        return {
          status: response.status,
          statusText: response.statusText,
          headers: Array.from(response.headers, ([name, value]) => `${name}: ${value}`).join(
            '\r\n',
          ),
          body: request.responseType === 'bytes' ? bytes : new TextDecoder().decode(bytes),
        }
      } catch (cause) {
        throw normalizeAppError(controller.signal.reason ?? cause, 'network-error')
      } finally {
        clearTimeout(timeout)
        unsubscribe?.()
      }
    },
  }
}

async function readBoundedBody(
  response: Response,
  limit: number,
  controller: AbortController,
): Promise<Uint8Array> {
  const reader = response.body?.getReader()
  if (!reader) return new Uint8Array()
  const bytes = new Uint8Array(limit)
  let size = 0
  try {
    for (;;) {
      // eslint-disable-next-line no-await-in-loop
      const { done, value } = await reader.read()
      if (done) return bytes.subarray(0, size)
      if (size + value.byteLength > limit) {
        controller.abort(new AppError('invalid-response', '测试曲目响应超出读取上限。'))
        controller.signal.throwIfAborted()
      }
      bytes.set(value, size)
      size += value.byteLength
    }
  } finally {
    reader.releaseLock()
  }
}
