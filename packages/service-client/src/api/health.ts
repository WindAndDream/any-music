import { AppError } from '@any-music/core'

import { createServiceApiClient, type ServiceTransport } from './client'

export type ServerRuntimeMode = 'local-service' | 'remote-service'

export interface HealthResponse {
  status: 'ok'
  mode: ServerRuntimeMode
  schemaVersion: number
}

export interface ProbeHealthOptions {
  baseUrl?: string | URL
  transport?: ServiceTransport
  signal?: AbortSignal
  timeoutMs?: number
}

const DEFAULT_HEALTH_TIMEOUT_MS = 3_000

export async function fetchHealth(options: ProbeHealthOptions = {}): Promise<HealthResponse> {
  const client = createServiceApiClient({
    baseUrl: options.baseUrl,
    transport: options.transport,
    defaultTimeoutMs: options.timeoutMs ?? DEFAULT_HEALTH_TIMEOUT_MS,
  })
  const { data } = await client.request<unknown>('api/v1/health', {
    method: 'GET',
    signal: options.signal,
    timeoutMs: options.timeoutMs ?? DEFAULT_HEALTH_TIMEOUT_MS,
  })
  if (!isHealthResponse(data)) {
    throw new AppError('invalid-response', '服务端健康检查响应格式无效。')
  }
  return data
}

function isHealthResponse(value: unknown): value is HealthResponse {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false
  const record = value as Record<string, unknown>
  return (
    record.status === 'ok' &&
    (record.mode === 'local-service' || record.mode === 'remote-service') &&
    typeof record.schemaVersion === 'number' &&
    Number.isSafeInteger(record.schemaVersion) &&
    record.schemaVersion >= 1
  )
}
