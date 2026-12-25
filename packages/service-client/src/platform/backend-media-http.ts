import { AppError, normalizeAppError } from '@any-music/core'
import type { HttpClient } from '@any-music/core'

import type { ServiceApiClient } from '../api/client'

const MAX_BACKEND_MEDIA_BYTES = 32 * 1024 * 1024

/**
 * Bounded HTTP client for Mediabunny Range/MSE playback, audio export, and custom
 * track composition against authorized `/api/v1/media/{grant}` backend endpoints.
 */
export function createBackendMediaHttpClient(
  getClient: () => ServiceApiClient | undefined,
): HttpClient {
  return {
    async request(request) {
      const client = getClient()
      if (!client) {
        throw new AppError('network-error', '尚未连接后端服务，无法读取媒体流。')
      }
      const method = (request.method ?? 'GET').toUpperCase()
      if (method !== 'GET' && method !== 'HEAD') {
        throw new AppError('access-denied', '媒体读取通道仅支持 GET/HEAD 请求。')
      }

      let target: URL
      let backendBase: URL
      try {
        target = new URL(request.url)
        backendBase = new URL(client.getBaseUrl())
      } catch {
        throw new AppError('invalid-input', '媒体请求地址无效。')
      }
      if (target.origin !== backendBase.origin || !target.pathname.includes('/api/v1/media/')) {
        throw new AppError('access-denied', '媒体读取通道仅允许访问当前后端签发的媒体流句柄。')
      }

      const controller = new AbortController()
      const cancel = () => controller.abort(new AppError('operation-cancelled'))
      const unsubscribe = request.cancellation?.subscribe(cancel)
      if (request.cancellation?.isCancelled()) cancel()

      try {
        controller.signal.throwIfAborted()
        const headers: Record<string, string> = {}
        if (request.headers) {
          for (const [key, value] of Object.entries(request.headers)) {
            if (key.toLowerCase() === 'range' || key.toLowerCase() === 'accept') {
              headers[key] = value
            }
          }
        }
        const maxBytes = Math.min(
          request.maxResponseBytes ?? MAX_BACKEND_MEDIA_BYTES,
          MAX_BACKEND_MEDIA_BYTES,
        )
        const response = await client.getTransport().send({
          url: target.href,
          method,
          headers,
          responseType: request.responseType === 'bytes' ? 'bytes' : 'text',
          signal: controller.signal,
          timeoutMs: request.timeoutMs ?? 20_000,
          maxResponseBytes: maxBytes,
        })
        controller.signal.throwIfAborted()
        const headerLines = Object.entries(response.headers)
          .map(([name, value]) => `${name}: ${value}`)
          .join('\r\n')
        return {
          status: response.status,
          statusText: '',
          headers: headerLines,
          body:
            request.responseType === 'bytes'
              ? (response.bytes ?? new Uint8Array())
              : (response.text ?? ''),
        }
      } catch (cause) {
        throw normalizeAppError(controller.signal.reason ?? cause, 'network-error')
      } finally {
        unsubscribe?.()
      }
    },
  }
}
