import { GM_xmlhttpRequest } from '$'
import type { GmXmlhttpRequestOption } from '$'
import { AppError } from '@any-music/core'
import type {
  ServiceTransport,
  ServiceTransportRequest,
  ServiceTransportResponse,
} from '@any-music/service-client'

type GmRequestDetails = GmXmlhttpRequestOption<'text' | 'arraybuffer'> & {
  fetch?: boolean
}

function parseResponseHeaders(raw: string | undefined): Record<string, string> {
  const headers: Record<string, string> = {}
  if (!raw) return headers
  for (const line of raw.split(/\r?\n/)) {
    const idx = line.indexOf(':')
    if (idx <= 0) continue
    const key = line.slice(0, idx).trim().toLowerCase()
    const value = line.slice(idx + 1).trim()
    if (key) headers[key] = value
  }
  return headers
}

/**
 * Userscript transport backed by `GM_xmlhttpRequest`.
 * Bypasses arbitrary host-page CORS and Mixed Content so Tampermonkey can connect
 * reliably to both `http://127.0.0.1:8787` and public cloud HTTPS deployments.
 */
export function createGmServiceTransport(): ServiceTransport {
  return {
    send(request: ServiceTransportRequest): Promise<ServiceTransportResponse> {
      if (request.signal?.aborted) {
        return Promise.reject(new AppError('operation-cancelled', '请求已取消。'))
      }
      return new Promise((resolve, reject) => {
        let settled = false
        let timeoutHandle: ReturnType<typeof setTimeout> | undefined

        const cleanup = (): void => {
          if (timeoutHandle !== undefined) clearTimeout(timeoutHandle)
          request.signal?.removeEventListener('abort', handleAbort)
        }

        const settle = (callback: () => void): void => {
          if (settled) return
          settled = true
          cleanup()
          callback()
        }

        const headers: Record<string, string> = {
          ...request.headers,
          'X-Any-Music-Client': 'userscript',
        }

        let data: string | Blob | undefined
        if (typeof request.body === 'string') {
          data = request.body
        } else if (request.body instanceof Uint8Array) {
          const copy = new Uint8Array(request.body.byteLength)
          copy.set(request.body)
          data = new Blob([copy.buffer], {
            type: headers['Content-Type'] ?? 'application/octet-stream',
          })
        }

        const details: GmRequestDetails = {
          method: request.method as GmRequestDetails['method'],
          url: request.url,
          headers,
          data,
          timeout: request.timeoutMs,
          anonymous: true,
          responseType: request.responseType === 'bytes' ? 'arraybuffer' : 'text',
          onload(response) {
            if (response.status === 0) {
              settle(() => reject(new AppError('network-error', '无法连接后端服务。')))
              return
            }
            const responseHeaders = parseResponseHeaders(response.responseHeaders)
            if (request.responseType === 'bytes') {
              const bytes = new Uint8Array((response.response as ArrayBuffer) ?? new ArrayBuffer(0))
              if (
                request.maxResponseBytes !== undefined &&
                bytes.byteLength > request.maxResponseBytes
              ) {
                settle(() =>
                  reject(new AppError('limit-exceeded', '服务端返回的资源超出允许的大小上限。')),
                )
                return
              }
              settle(() => resolve({ status: response.status, headers: responseHeaders, bytes }))
              return
            }
            settle(() =>
              resolve({
                status: response.status,
                headers: responseHeaders,
                text: response.responseText ?? '',
              }),
            )
          },
          onerror() {
            settle(() =>
              reject(
                new AppError(
                  'network-error',
                  '无法连接后端服务，请检查服务地址和 Tampermonkey 跨域授权。',
                ),
              ),
            )
          },
          ontimeout() {
            settle(() => reject(new AppError('request-timeout', '连接后端服务超时，请稍后重试。')))
          },
          onabort() {
            settle(() => reject(new AppError('operation-cancelled', '请求已取消。')))
          },
        }

        const handle = GM_xmlhttpRequest(details)

        const handleAbort = (): void => {
          settle(() => {
            handle.abort()
            reject(new AppError('operation-cancelled', '请求已取消。'))
          })
        }

        request.signal?.addEventListener('abort', handleAbort, { once: true })
        timeoutHandle = setTimeout(() => {
          settle(() => {
            handle.abort()
            reject(new AppError('request-timeout', '连接后端服务超时，请稍后重试。'))
          })
        }, request.timeoutMs)
      })
    },
  }
}
