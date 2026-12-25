import { AppError, sanitizeAppErrorState } from '@any-music/core'

const DEFAULT_TIMEOUT_MS = 15_000
const DEFAULT_MAX_BINARY_BYTES = 512 * 1024

export interface WebApiClient {
  request<T>(path: string, options?: ApiRequestOptions): Promise<ApiResponse<T>>
  uploadBinary<T>(path: string, options: BinaryUploadOptions): Promise<ApiResponse<T>>
  requestBinary(path: string, options?: BinaryReadOptions): Promise<BinaryApiResponse>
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

export interface BinaryUploadOptions {
  method?: 'POST' | 'PUT'
  body: Uint8Array
  contentType: string
  signal?: AbortSignal
  timeoutMs?: number
}

export interface BinaryReadOptions {
  signal?: AbortSignal
  timeoutMs?: number
  maxBytes?: number
  ifNoneMatch?: string
  allowNotModified?: boolean
}

export interface ApiResponse<T> {
  status: number
  etag?: string
  data: T
}

export interface BinaryApiResponse {
  status: number
  etag?: string
  contentType: string
  bytes: Uint8Array
}

async function decodeErrorResponse(response: Response): Promise<never> {
  const isJson = response.headers.get('Content-Type')?.startsWith('application/json') ?? false
  if (isJson) {
    let payload: unknown
    try {
      payload = await response.json()
    } catch {
      payload = undefined
    }
    const errorBody =
      payload !== null && typeof payload === 'object' && 'error' in payload
        ? (payload as { error?: unknown }).error
        : undefined
    const parsed = sanitizeAppErrorState(errorBody)
    if (response.status === 401) throw new AppError('not-authenticated', parsed?.message)
    if (response.status === 403) throw new AppError('access-denied', parsed?.message)
    if (parsed) throw new AppError(parsed.code, parsed.message)
  }
  if (response.status === 401) throw new AppError('not-authenticated')
  if (response.status === 403) throw new AppError('access-denied')
  if (response.status === 404) throw new AppError('not-found')
  throw new AppError(
    response.status === 409
      ? 'conflict'
      : response.status === 503
        ? 'rate-limited'
        : 'network-error',
  )
}

async function readBoundedBinaryBody(response: Response, maxBytes: number): Promise<Uint8Array> {
  const contentLengthHeader = response.headers.get('Content-Length')
  if (contentLengthHeader) {
    const declared = Number(contentLengthHeader)
    if (Number.isFinite(declared) && declared > maxBytes) {
      throw new AppError('limit-exceeded', '服务端返回的资源超出允许的大小上限。')
    }
  }
  const reader = response.body?.getReader()
  if (!reader) {
    const buffer = new Uint8Array(await response.arrayBuffer())
    if (buffer.byteLength > maxBytes) {
      throw new AppError('limit-exceeded', '服务端返回的资源超出允许的大小上限。')
    }
    return buffer
  }
  const chunks: Uint8Array[] = []
  let total = 0
  try {
    for (;;) {
      // eslint-disable-next-line no-await-in-loop
      const { done, value } = await reader.read()
      if (done) break
      if (!value) continue
      total += value.byteLength
      if (total > maxBytes) {
        void reader.cancel().catch(() => {})
        throw new AppError('limit-exceeded', '服务端返回的资源超出允许的大小上限。')
      }
      chunks.push(value)
    }
  } finally {
    reader.releaseLock()
  }
  const merged = new Uint8Array(total)
  let offset = 0
  for (const chunk of chunks) {
    merged.set(chunk, offset)
    offset += chunk.byteLength
  }
  return merged
}

export function createWebApiClient(config: WebApiClientConfig = {}): WebApiClient {
  const defaultTimeoutMs = config.defaultTimeoutMs ?? DEFAULT_TIMEOUT_MS

  async function executeFetch(
    path: string,
    init: {
      method: string
      headers: Headers
      body?: BodyInit
      signal?: AbortSignal
      timeoutMs?: number
    },
  ): Promise<Response> {
    if (!window.isSecureContext) {
      throw new AppError('access-denied', '请通过 HTTPS 或本机回环地址访问服务端。')
    }

    const base = config.baseUrl ?? window.location.href
    const endpoint = new URL(path, base)
    const token = config.getToken?.()
    if (token) init.headers.set('Authorization', `Bearer ${token}`)

    const timeoutMs = init.timeoutMs ?? defaultTimeoutMs
    const timeoutSignal = AbortSignal.timeout(timeoutMs)
    const combinedSignal = init.signal
      ? AbortSignal.any([init.signal, timeoutSignal])
      : timeoutSignal

    try {
      return await fetch(endpoint, {
        method: init.method,
        headers: init.headers,
        body: init.body,
        signal: combinedSignal,
        credentials: 'omit',
        mode: 'same-origin',
        redirect: 'error',
        cache: 'no-store',
      })
    } catch (cause) {
      if (init.signal?.aborted) {
        throw new AppError('operation-cancelled', '请求已取消。', { cause })
      }
      if (timeoutSignal.aborted) {
        throw new AppError('request-timeout', '请求超时，请检查网络连接后重试。', { cause })
      }
      throw new AppError('network-error', '无法连接服务端。', { cause })
    }
  }

  async function parseJsonResponse<T>(
    response: Response,
    allowNotModified?: boolean,
  ): Promise<ApiResponse<T>> {
    const etag = response.headers.get('ETag') ?? undefined
    if (response.status === 304 && allowNotModified) {
      return { status: 304, etag, data: undefined as T }
    }

    const isJson = response.headers.get('Content-Type')?.startsWith('application/json') ?? false
    if (!isJson) {
      if (!response.ok) return decodeErrorResponse(response)
      throw new AppError('network-error', '服务端未返回 JSON 响应，请检查部署地址。')
    }

    if (!response.ok) return decodeErrorResponse(response)

    let payload: unknown
    try {
      payload = await response.json()
    } catch (cause) {
      throw new AppError('invalid-response', '服务端返回的 JSON 数据无效。', { cause })
    }
    return { status: response.status, etag, data: payload as T }
  }

  return {
    async request<T>(path: string, options: ApiRequestOptions = {}): Promise<ApiResponse<T>> {
      const headers = new Headers()
      if (options.body !== undefined) headers.set('Content-Type', 'application/json')
      if (options.ifMatch) headers.set('If-Match', options.ifMatch)
      if (options.ifNoneMatch) headers.set('If-None-Match', options.ifNoneMatch)

      const response = await executeFetch(path, {
        method: options.method ?? 'GET',
        headers,
        body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
        signal: options.signal,
        timeoutMs: options.timeoutMs,
      })
      return parseJsonResponse<T>(response, options.allowNotModified)
    },

    async uploadBinary<T>(path: string, options: BinaryUploadOptions): Promise<ApiResponse<T>> {
      const headers = new Headers()
      headers.set('Content-Type', options.contentType)
      const payload = new Uint8Array(options.body.byteLength)
      payload.set(options.body)

      const response = await executeFetch(path, {
        method: options.method ?? 'POST',
        headers,
        body: payload.buffer,
        signal: options.signal,
        timeoutMs: options.timeoutMs,
      })
      return parseJsonResponse<T>(response)
    },

    async requestBinary(path: string, options: BinaryReadOptions = {}): Promise<BinaryApiResponse> {
      const headers = new Headers()
      if (options.ifNoneMatch) headers.set('If-None-Match', options.ifNoneMatch)

      const response = await executeFetch(path, {
        method: 'GET',
        headers,
        signal: options.signal,
        timeoutMs: options.timeoutMs,
      })
      const etag = response.headers.get('ETag') ?? undefined
      if (response.status === 304 && options.allowNotModified) {
        return { status: 304, etag, contentType: '', bytes: new Uint8Array() }
      }
      if (!response.ok) return decodeErrorResponse(response)

      const contentType = response.headers.get('Content-Type')?.split(';')[0]?.trim() ?? ''
      const maxBytes = options.maxBytes ?? DEFAULT_MAX_BINARY_BYTES
      const bytes = await readBoundedBinaryBody(response, maxBytes)
      return { status: response.status, etag, contentType, bytes }
    },
  }
}

export function formatRevisionTag(revision: number): string {
  return `"${revision}"`
}
