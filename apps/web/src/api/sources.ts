import type { MediaQuality, Track } from '@any-music/core'

import type { WebApiClient } from './client'

export interface ServerSourceGatewayBudget {
  maxQueryUtf16: number
  maxPageSize: number
  maxPageNumber: number
  maxResponseBytes: number
  requestTimeoutMs: number
}

export interface ServerReadOnlySourceCapabilities {
  search: boolean
  resolveMedia: boolean
}

export interface ServerReadOnlySourceDescriptor {
  id: string
  name: string
  description?: string
  capabilities: ServerReadOnlySourceCapabilities
  budget: ServerSourceGatewayBudget
}

export interface ServerSourceSearchRequest {
  query: string
  page?: number
  pageSize?: number
}

export interface ServerSourceSearchResponse {
  items: Track[]
  pageNumber: number
  pageSize: number
  total?: number
  hasMore: boolean
}

export interface ServerSourceResolveRequest {
  resourceId: string
  qualityId?: string
}

export interface ServerSourceResolvedMedia {
  url: string
  backupUrls: string[]
  mimeType: string
  quality: MediaQuality
  availableQualities: MediaQuality[]
  durationMs?: number
  loadingStrategy: 'eager' | 'range'
}

export interface ServerSourceResolveResponse {
  media: ServerSourceResolvedMedia
}

export async function listServerSources(
  client: WebApiClient,
  signal?: AbortSignal,
): Promise<ServerReadOnlySourceDescriptor[]> {
  const response = await client.request<{ sources: ServerReadOnlySourceDescriptor[] }>(
    'api/v1/sources',
    { signal },
  )
  return response.data.sources
}

export async function searchServerSource(
  client: WebApiClient,
  sourceId: string,
  payload: ServerSourceSearchRequest,
  signal?: AbortSignal,
): Promise<ServerSourceSearchResponse> {
  const response = await client.request<ServerSourceSearchResponse>(
    `api/v1/sources/${encodeURIComponent(sourceId)}/search`,
    {
      method: 'POST',
      body: payload,
      signal,
    },
  )
  return response.data
}

export async function resolveServerSourceMedia(
  client: WebApiClient,
  sourceId: string,
  payload: ServerSourceResolveRequest,
  signal?: AbortSignal,
): Promise<ServerSourceResolveResponse> {
  const response = await client.request<ServerSourceResolveResponse>(
    `api/v1/sources/${encodeURIComponent(sourceId)}/resolve`,
    {
      method: 'POST',
      body: payload,
      signal,
    },
  )
  return response.data
}
