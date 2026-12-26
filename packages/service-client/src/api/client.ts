import { AppError, sanitizeAppErrorState } from '@any-music/core'

const DEFAULT_TIMEOUT_MS = 15_000
const DEFAULT_MAX_BINARY_BYTES = 512 * 1024

export interface ServiceTransportRequest {
  url: string
  method: string
  headers: Record<string, string>
  body?: string | Uint8Array
  responseType: 'text' | 'bytes'
  signal?: AbortSignal
  timeoutMs: number
  maxResponseBytes?: number
}

export interface ServiceTransportResponse {
  status: number
  headers: Record<string, string>
  text?: string
  bytes?: Uint8Array
}

/**
 * Pluggable transport so Web (`fetch`), Userscript (`GM_xmlhttpRequest`), and
 * Tauri (`fetch` / native HTTP) share one backend client implementation.
 */
export interface ServiceTransport {
  send(request: ServiceTransportRequest): Promise<ServiceTransportResponse>
}

export interface FetchTransportOptions {
  clientHeader?: 'web' | 'tauri'
}

export function createFetchTransport(options: FetchTransportOptions = {}): ServiceTransport {
  return {
    async send(request) {
      const endpoint = new URL(request.url)
      const isSameOrigin =
        typeof window !== 'undefined' && endpoint.origin === window.location.origin
      if (
        typeof window !== 'undefined' &&
        !window.isSecureContext &&
        endpoint.hostname !== '127.0.0.1' &&
        endpoint.hostname !== 'localhost'
      ) {
        throw new AppError('access-denied', '请通过 HTTPS 或本机回环地址访问服务端。')
      }

      const headers = new Headers(request.headers)
      if (options.clientHeader === 'tauri') {
        headers.set('X-Any-Music-Client', 'tauri')
      }

      const timeoutSignal = AbortSignal.timeout(request.timeoutMs)
      const combinedSignal = request.signal
        ? AbortSignal.any([request.signal, timeoutSignal])
        : timeoutSignal

      let bodyInit: BodyInit | undefined
      if (typeof request.body === 'string') {
        bodyInit = request.body
      } else if (request.body instanceof Uint8Array) {
        const copy = new Uint8Array(request.body.byteLength)
        copy.set(request.body)
        bodyInit = copy.buffer
      }

      let response: Response
      try {
        response = await fetch(endpoint, {
          method: request.method,
          headers,
          body: bodyInit,
          signal: combinedSignal,
          credentials: 'omit',
          mode: isSameOrigin ? 'same-origin' : 'cors',
          redirect: 'error',
          cache: 'no-store',
        })
      } catch (cause) {
        if (request.signal?.aborted) {
          throw new AppError('operation-cancelled', '请求已取消。', { cause })
        }
        if (timeoutSignal.aborted) {
          throw new AppError('request-timeout', '请求超时，请检查网络连接后重试。', { cause })
        }
        throw new AppError('network-error', '无法连接服务端。', { cause })
      }

      const responseHeaders: Record<string, string> = {}
      response.headers.forEach((value, key) => {
        responseHeaders[key.toLowerCase()] = value
      })

      if (request.responseType === 'bytes') {
        const maxBytes = request.maxResponseBytes ?? DEFAULT_MAX_BINARY_BYTES
        const bytes = await readBoundedBinaryBody(response, maxBytes)
        return { status: response.status, headers: responseHeaders, bytes }
      }

      const text = await response.text()
      return { status: response.status, headers: responseHeaders, text }
    },
  }
}

export interface ServiceApiClient {
  request<T>(path: string, options?: ApiRequestOptions): Promise<ApiResponse<T>>
  uploadBinary<T>(path: string, options: BinaryUploadOptions): Promise<ApiResponse<T>>
  requestBinary(path: string, options?: BinaryReadOptions): Promise<BinaryApiResponse>
  resolveUrl(path: string): string
  getBaseUrl(): string
  getTransport(): ServiceTransport
}

export interface ServiceApiClientConfig {
  baseUrl?: string | URL
  getToken?: () => string | undefined
  defaultTimeoutMs?: number
  transport?: ServiceTransport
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

function decodeErrorResponse(
  status: number,
  headers: Record<string, string>,
  text?: string,
): never {
  const contentType = headers['content-type'] ?? ''
  const isJson = contentType.startsWith('application/json')
  if (isJson && text) {
    let payload: unknown
    try {
      payload = JSON.parse(text)
    } catch {
      payload = undefined
    }
    const errorBody =
      payload !== null && typeof payload === 'object' && 'error' in payload
        ? (payload as { error?: unknown }).error
        : undefined
    const parsed = sanitizeAppErrorState(errorBody)
    if (status === 401) throw new AppError('not-authenticated', parsed?.message)
    if (status === 403) throw new AppError('access-denied', parsed?.message)
    if (parsed) throw new AppError(parsed.code, parsed.message)
  }
  if (status === 401) throw new AppError('not-authenticated')
  if (status === 403) throw new AppError('access-denied')
  if (status === 404 || status === 405) throw new AppError('not-found')
  throw new AppError(
    status === 409 ? 'conflict' : status === 503 ? 'rate-limited' : 'network-error',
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

function normalizeBaseUrl(raw?: string | URL): string {
  if (!raw) {
    return typeof window !== 'undefined' ? window.location.href : 'http://127.0.0.1:8787/'
  }
  const text = typeof raw === 'string' ? raw.trim() : raw.href
  if (!text) {
    return typeof window !== 'undefined' ? window.location.href : 'http://127.0.0.1:8787/'
  }
  const parsed = new URL(text)
  if (!parsed.pathname.endsWith('/')) {
    parsed.pathname = `${parsed.pathname}/`
  }
  return parsed.href
}

export function createServiceApiClient(config: ServiceApiClientConfig = {}): ServiceApiClient {
  const defaultTimeoutMs = config.defaultTimeoutMs ?? DEFAULT_TIMEOUT_MS
  const transport = config.transport ?? createFetchTransport()
  const baseUrl = normalizeBaseUrl(config.baseUrl)

  function resolveUrl(path: string): string {
    const normalizedPath = path.replace(/^\.\//, '').replace(/^\//, '')
    return new URL(normalizedPath, baseUrl).href
  }

  function buildHeaders(extra: Record<string, string>): Record<string, string> {
    const headers = { ...extra }
    const token = config.getToken?.()
    if (token) headers.Authorization = `Bearer ${token}`
    return headers
  }

  function parseJsonResponse<T>(
    response: ServiceTransportResponse,
    allowNotModified?: boolean,
  ): ApiResponse<T> {
    const etag = response.headers.etag
    if (response.status === 304 && allowNotModified) {
      return { status: 304, etag, data: undefined as T }
    }
    if (response.status === 204) {
      return { status: 204, etag, data: undefined as T }
    }
    const contentType = response.headers['content-type'] ?? ''
    const isJson = contentType.startsWith('application/json')
    if (!isJson) {
      if (response.status < 200 || response.status >= 300) {
        decodeErrorResponse(response.status, response.headers, response.text)
      }
      throw new AppError('invalid-response', '服务端未返回 JSON 响应，请检查服务地址。')
    }
    if (response.status < 200 || response.status >= 300) {
      decodeErrorResponse(response.status, response.headers, response.text)
    }
    let payload: unknown
    try {
      payload = JSON.parse(response.text ?? '')
    } catch (cause) {
      throw new AppError('invalid-response', '服务端返回的 JSON 数据无效。', { cause })
    }
    return { status: response.status, etag, data: payload as T }
  }

  return {
    resolveUrl,
    getBaseUrl: () => baseUrl,
    getTransport: () => transport,

    async request<T>(path: string, options: ApiRequestOptions = {}): Promise<ApiResponse<T>> {
      const headers: Record<string, string> = {}
      if (options.body !== undefined) headers['Content-Type'] = 'application/json'
      if (options.ifMatch) headers['If-Match'] = options.ifMatch
      if (options.ifNoneMatch) headers['If-None-Match'] = options.ifNoneMatch

      const response = await transport.send({
        url: resolveUrl(path),
        method: options.method ?? 'GET',
        headers: buildHeaders(headers),
        body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
        responseType: 'text',
        signal: options.signal,
        timeoutMs: options.timeoutMs ?? defaultTimeoutMs,
      })
      return parseJsonResponse<T>(response, options.allowNotModified)
    },

    async uploadBinary<T>(path: string, options: BinaryUploadOptions): Promise<ApiResponse<T>> {
      const response = await transport.send({
        url: resolveUrl(path),
        method: options.method ?? 'POST',
        headers: buildHeaders({ 'Content-Type': options.contentType }),
        body: options.body,
        responseType: 'text',
        signal: options.signal,
        timeoutMs: options.timeoutMs ?? defaultTimeoutMs,
      })
      return parseJsonResponse<T>(response)
    },

    async requestBinary(path: string, options: BinaryReadOptions = {}): Promise<BinaryApiResponse> {
      const headers: Record<string, string> = {}
      if (options.ifNoneMatch) headers['If-None-Match'] = options.ifNoneMatch

      const response = await transport.send({
        url: resolveUrl(path),
        method: 'GET',
        headers: buildHeaders(headers),
        responseType: 'bytes',
        signal: options.signal,
        timeoutMs: options.timeoutMs ?? defaultTimeoutMs,
        maxResponseBytes: options.maxBytes ?? DEFAULT_MAX_BINARY_BYTES,
      })
      const etag = response.headers.etag
      if (response.status === 304 && options.allowNotModified) {
        return { status: 304, etag, contentType: '', bytes: new Uint8Array() }
      }
      if (response.status < 200 || response.status >= 300) {
        const text = response.bytes ? new TextDecoder().decode(response.bytes) : undefined
        decodeErrorResponse(response.status, response.headers, text)
      }
      const contentType = (response.headers['content-type'] ?? '').split(';')[0]?.trim() ?? ''
      return {
        status: response.status,
        etag,
        contentType,
        bytes: response.bytes ?? new Uint8Array(),
      }
    },
  }
}

export function formatRevisionTag(revision: number): string {
  return `"${revision}"`
}
