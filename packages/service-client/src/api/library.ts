import type {
  CustomTrackSourceCredit,
  LibraryUserProfile,
  PlaybackHistoryEntry,
  SegmentRecipe,
  Track,
} from '@any-music/core'

import { formatRevisionTag, type ServiceApiClient } from './client'
import type { ServerPlaylistDetail } from './playlists'

export interface ServerTrackRecord {
  track: Track
  customName?: string
  favoritedAtMs?: number
  addedAtMs: number
  updatedAtMs: number
}

export interface ServerCustomTrackAsset {
  trackId: string
  version: number
  recipe: SegmentRecipe[]
  creator: LibraryUserProfile
  sourceCredits: CustomTrackSourceCredit[]
  createdAtMs: number
}

export interface ServerLibrarySettings {
  historyLimit: number
}

export interface ServerLibrarySnapshot {
  schemaVersion: number
  revision: number
  profile: LibraryUserProfile
  settings: ServerLibrarySettings
  tracks: ServerTrackRecord[]
  playlists: ServerPlaylistDetail[]
  history: PlaybackHistoryEntry[]
  customTracks: ServerCustomTrackAsset[]
}

export interface UpsertCustomTrackPayload {
  version: number
  recipe: SegmentRecipe[]
  creator: LibraryUserProfile
  sourceCredits: CustomTrackSourceCredit[]
  createdAtMs: number
}

export interface UpsertTrackPayload {
  track: Track
  customName?: string
  favoritedAtMs?: number
  addedAtMs?: number
  customTrack?: UpsertCustomTrackPayload
}

export interface UpsertHistoryPayload {
  id?: string
  startedAtMs: number
  updatedAtMs: number
  positionMs: number
  durationMs?: number
  completed: boolean
  completedAtMs?: number
  playCount?: number
  customTrackVersion?: number
}

export interface UpdateLibrarySettingsPayload {
  historyLimit?: number
  displayName?: string
}

export interface ImportPlaylistPayload {
  id?: string
  name: string
  description?: string
  coverId?: string
  trackIds: string[]
  createdAtMs?: number
  updatedAtMs?: number
}

export interface ImportHistoryPayload extends UpsertHistoryPayload {
  trackId: string
}

export interface LibraryImportPayload {
  displayName?: string
  settings?: ServerLibrarySettings
  tracks: UpsertTrackPayload[]
  customTracks: ServerCustomTrackAsset[]
  playlists: ImportPlaylistPayload[]
  history: ImportHistoryPayload[]
}

export interface LibraryImportCounts {
  tracks: number
  customTracks: number
  playlists: number
  history: number
}

export interface NamespaceListItem {
  key: string
  value: unknown
  revision: number
  updatedAtMs: number
}

export interface NamespaceListResponse {
  namespace: string
  entries: NamespaceListItem[]
}

export interface NamespaceEntryResponse {
  namespace: string
  key: string
  value: unknown
  revision: number
  updatedAtMs: number
}

export async function getLibrarySnapshot(
  client: ServiceApiClient,
  options: { ifNoneMatch?: string; signal?: AbortSignal } = {},
): Promise<
  | { notModified: false; snapshot: ServerLibrarySnapshot; etag?: string }
  | { notModified: true; etag?: string }
> {
  const response = await client.request<ServerLibrarySnapshot>('api/v1/library', {
    method: 'GET',
    ifNoneMatch: options.ifNoneMatch,
    allowNotModified: Boolean(options.ifNoneMatch),
    signal: options.signal,
  })
  if (response.status === 304) {
    return { notModified: true, etag: response.etag }
  }
  return { notModified: false, snapshot: response.data, etag: response.etag }
}

export async function upsertTrack(
  client: ServiceApiClient,
  trackId: string,
  input: UpsertTrackPayload,
  signal?: AbortSignal,
): Promise<{
  track: ServerTrackRecord
  customTrack?: ServerCustomTrackAsset
  libraryRevision: number
}> {
  const { data } = await client.request<{
    track: ServerTrackRecord
    customTrack?: ServerCustomTrackAsset
    libraryRevision: number
  }>(`api/v1/library/tracks/${encodeURIComponent(trackId)}`, {
    method: 'PUT',
    body: input,
    signal,
  })
  return data
}

export async function deleteTrack(
  client: ServiceApiClient,
  trackId: string,
  signal?: AbortSignal,
): Promise<{ deletedTrackId: string; libraryRevision: number }> {
  const { data } = await client.request<{ deletedTrackId: string; libraryRevision: number }>(
    `api/v1/library/tracks/${encodeURIComponent(trackId)}`,
    { method: 'DELETE', signal },
  )
  return data
}

export async function importLibrary(
  client: ServiceApiClient,
  input: LibraryImportPayload,
  signal?: AbortSignal,
): Promise<{ imported: LibraryImportCounts; libraryRevision: number }> {
  const { data } = await client.request<{
    imported: LibraryImportCounts
    libraryRevision: number
  }>('api/v1/library/import', {
    method: 'POST',
    body: input,
    signal,
    timeoutMs: 30_000,
  })
  return data
}

export async function upsertHistory(
  client: ServiceApiClient,
  trackId: string,
  input: UpsertHistoryPayload,
  signal?: AbortSignal,
): Promise<{ entry: PlaybackHistoryEntry; libraryRevision: number }> {
  const { data } = await client.request<{
    entry: PlaybackHistoryEntry
    libraryRevision: number
  }>(`api/v1/library/history/${encodeURIComponent(trackId)}`, {
    method: 'PUT',
    body: input,
    signal,
  })
  return data
}

export async function clearHistory(
  client: ServiceApiClient,
  signal?: AbortSignal,
): Promise<{ cleared: number; libraryRevision: number }> {
  const { data } = await client.request<{ cleared: number; libraryRevision: number }>(
    'api/v1/library/history',
    { method: 'DELETE', signal },
  )
  return data
}

export async function updateLibrarySettings(
  client: ServiceApiClient,
  input: UpdateLibrarySettingsPayload,
  signal?: AbortSignal,
): Promise<{
  profile: LibraryUserProfile
  settings: ServerLibrarySettings
  libraryRevision: number
}> {
  const { data } = await client.request<{
    profile: LibraryUserProfile
    settings: ServerLibrarySettings
    libraryRevision: number
  }>('api/v1/library/settings', {
    method: 'PATCH',
    body: input,
    signal,
  })
  return data
}

export async function listNamespace(
  client: ServiceApiClient,
  namespace: string,
  signal?: AbortSignal,
): Promise<NamespaceListResponse> {
  const { data } = await client.request<NamespaceListResponse>(
    `api/v1/namespaces/${encodeURIComponent(namespace)}`,
    { method: 'GET', signal },
  )
  return data
}

export async function getNamespaceEntry(
  client: ServiceApiClient,
  namespace: string,
  key: string,
  signal?: AbortSignal,
): Promise<NamespaceEntryResponse> {
  const { data } = await client.request<NamespaceEntryResponse>(
    `api/v1/namespaces/${encodeURIComponent(namespace)}/${encodeURIComponent(key)}`,
    { method: 'GET', signal },
  )
  return data
}

export async function putNamespaceEntry(
  client: ServiceApiClient,
  namespace: string,
  key: string,
  input: { value: unknown; expectedRevision?: number },
  signal?: AbortSignal,
): Promise<NamespaceEntryResponse> {
  const { data } = await client.request<NamespaceEntryResponse>(
    `api/v1/namespaces/${encodeURIComponent(namespace)}/${encodeURIComponent(key)}`,
    {
      method: 'PUT',
      body: input,
      signal,
    },
  )
  return data
}

export async function deleteNamespaceEntry(
  client: ServiceApiClient,
  namespace: string,
  key: string,
  options: { expectedRevision?: number; signal?: AbortSignal } = {},
): Promise<{ namespace: string; key: string; deleted: true }> {
  const { data } = await client.request<{ namespace: string; key: string; deleted: true }>(
    `api/v1/namespaces/${encodeURIComponent(namespace)}/${encodeURIComponent(key)}`,
    {
      method: 'DELETE',
      ifMatch:
        options.expectedRevision !== undefined
          ? formatRevisionTag(options.expectedRevision)
          : undefined,
      signal: options.signal,
    },
  )
  return data
}
