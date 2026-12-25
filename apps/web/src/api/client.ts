import { AppError, sanitizeAppErrorState } from '@any-music/core'

const DEFAULT_TIMEOUT_MS = 15_000

export interface WebApiClient {
  request<T>(path: string, options?: ApiRequestOptions): Promise<ApiResponse<T>>
}

export interface WebApiClientConfig {
  baseUrl?: string | URL
  getToken?: () => string | undefined
  defaultTimeoutMs?: number
}

export interface ApiRequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE'
  body?: unknown
  signal?: AbortSignal
  timeoutMs?: number
  ifMatch?: string
  ifNoneMatch?: string
  allowNotModified?: boolean
}

export interface ApiResponse<T> {
  status: number
  etag?: string
  data: T
}

export function createWebApiClient(config: WebApiClientConfig = {}): WebApiClient {
  const defaultTimeoutMs = config.defaultTimeoutMs ?? DEFAULT_TIMEOUT_MS

  return {
    async request<T>(path: string, options: ApiRequestOptions = {}): Promise<ApiResponse<T>> {
      if (!window.isSecureContext) {
        throw new AppError('access-denied', '请通过 HTTPS 或本机回环地址访问服务端。')
      }

      const base = config.baseUrl ?? window.location.href
      const endpoint = new URL(path, base)
      const headers = new Headers()
      const token = config.getToken?.()
      if (token) headers.set('Authorization', `Bearer ${token}`)
      if (options.body !== undefined) headers.set('Content-Type', 'application/json')
      if (options.ifMatch) headers.set('If-Match', options.ifMatch)
      if (options.ifNoneMatch) headers.set('If-None-Match', options.ifNoneMatch)

      const timeoutMs = options.timeoutMs ?? defaultTimeoutMs
      const timeoutSignal = AbortSignal.timeout(timeoutMs)
      const combinedSignal = options.signal
        ? AbortSignal.any([options.signal, timeoutSignal])
        : timeoutSignal

      let response: Response
      try {
        response = await fetch(endpoint, {
          method: options.method ?? 'GET',
          headers,
          body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
          signal: combinedSignal,
          credentials: 'omit',
          mode: 'same-origin',
          redirect: 'error',
          cache: 'no-store',
        })
      } catch (cause) {
        if (options.signal?.aborted) {
          throw new AppError('operation-cancelled', '请求已取消。', { cause })
        }
        if (timeoutSignal.aborted) {
          throw new AppError('request-timeout', '请求超时，请检查网络连接后重试。', { cause })
        }
        throw new AppError('network-error', '无法连接服务端。', { cause })
      }

      const etag = response.headers.get('ETag') ?? undefined
      if (response.status === 304 && options.allowNotModified) {
        return { status: 304, etag, data: undefined as T }
      }

      const isJson = response.headers.get('Content-Type')?.startsWith('application/json') ?? false
      if (!isJson) {
        if (response.status === 401) throw new AppError('not-authenticated')
        if (response.status === 403) throw new AppError('access-denied')
        if (response.status === 404) throw new AppError('not-found')
        throw new AppError('network-error', '服务端未返回 JSON 响应，请检查部署地址。')
      }

      let payload: unknown
      try {
        payload = await response.json()
      } catch (cause) {
        throw new AppError('invalid-response', '服务端返回的 JSON 数据无效。', { cause })
      }

      if (!response.ok) {
        const errorBody =
          payload !== null && typeof payload === 'object' && 'error' in payload
            ? (payload as { error?: unknown }).error
            : undefined
        const parsed = sanitizeAppErrorState(errorBody)
        if (response.status === 401) {
          throw new AppError('not-authenticated', parsed?.message)
        }
        if (response.status === 403) {
          throw new AppError('access-denied', parsed?.message)
        }
        if (parsed) {
          throw new AppError(parsed.code, parsed.message)
        }
        throw new AppError(
          response.status === 409
            ? 'conflict'
            : response.status === 404
              ? 'not-found'
              : response.status === 503
                ? 'rate-limited'
                : 'network-error',
        )
      }

      return { status: response.status, etag, data: payload as T }
    },
  }
}

export function formatRevisionTag(revision: number): string {
  return `"${revision}"`
}
