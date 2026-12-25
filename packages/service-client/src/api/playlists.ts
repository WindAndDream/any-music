import type { MusicPlaylist } from '@any-music/core'

import { formatRevisionTag, type ServiceApiClient } from './client'

export type ServerPlaylistSummary = Pick<
  MusicPlaylist,
  'id' | 'name' | 'description' | 'createdAtMs'
>

export interface ServerPlaylistDetail extends MusicPlaylist {
  revision: number
}

export interface PlaylistListResponse {
  playlists: ServerPlaylistSummary[]
  canCreate: boolean
}

export interface CreatePlaylistRequest {
  name: string
  description?: string
}

export interface UpdatePlaylistRequest {
  name?: string
  description?: string | null
  coverId?: string | null
  expectedRevision?: number
}

export interface ReplacePlaylistTracksRequest {
  trackIds: string[]
  expectedRevision?: number
}

export interface ReorderPlaylistsRequest {
  playlistIds: string[]
  expectedLibraryRevision?: number
}

export async function listPlaylists(
  client: ServiceApiClient,
  signal?: AbortSignal,
): Promise<PlaylistListResponse> {
  const { data } = await client.request<PlaylistListResponse>('api/v1/playlists', {
    method: 'GET',
    signal,
  })
  return data
}

export async function createPlaylist(
  client: ServiceApiClient,
  input: CreatePlaylistRequest,
  signal?: AbortSignal,
): Promise<{ playlist: ServerPlaylistSummary; revision: number }> {
  const { data } = await client.request<{ playlist: ServerPlaylistSummary }>('api/v1/playlists', {
    method: 'POST',
    body: {
      name: input.name,
      description: input.description ?? '',
    },
    signal,
  })
  return { playlist: data.playlist, revision: 1 }
}

export async function getPlaylist(
  client: ServiceApiClient,
  playlistId: string,
  signal?: AbortSignal,
): Promise<ServerPlaylistDetail> {
  const { data } = await client.request<{ playlist: ServerPlaylistDetail }>(
    `api/v1/playlists/${encodeURIComponent(playlistId)}`,
    { method: 'GET', signal },
  )
  return data.playlist
}

export async function updatePlaylist(
  client: ServiceApiClient,
  playlistId: string,
  input: UpdatePlaylistRequest,
  signal?: AbortSignal,
): Promise<{ playlist: ServerPlaylistDetail; libraryRevision: number }> {
  const { data } = await client.request<{
    playlist: ServerPlaylistDetail
    libraryRevision: number
  }>(`api/v1/playlists/${encodeURIComponent(playlistId)}`, {
    method: 'PATCH',
    body: input,
    signal,
  })
  return data
}

export async function deletePlaylist(
  client: ServiceApiClient,
  playlistId: string,
  options: { expectedRevision?: number; signal?: AbortSignal } = {},
): Promise<{ deletedId: string; libraryRevision: number }> {
  const { data } = await client.request<{ deletedId: string; libraryRevision: number }>(
    `api/v1/playlists/${encodeURIComponent(playlistId)}`,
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

export async function reorderPlaylists(
  client: ServiceApiClient,
  input: ReorderPlaylistsRequest,
  signal?: AbortSignal,
): Promise<{ playlistIds: string[]; libraryRevision: number }> {
  const { data } = await client.request<{ playlistIds: string[]; libraryRevision: number }>(
    'api/v1/playlists/order',
    {
      method: 'PUT',
      body: input,
      signal,
    },
  )
  return data
}

export async function replacePlaylistTracks(
  client: ServiceApiClient,
  playlistId: string,
  input: ReplacePlaylistTracksRequest,
  signal?: AbortSignal,
): Promise<{ playlist: ServerPlaylistDetail; libraryRevision: number }> {
  const { data } = await client.request<{
    playlist: ServerPlaylistDetail
    libraryRevision: number
  }>(`api/v1/playlists/${encodeURIComponent(playlistId)}/tracks`, {
    method: 'PUT',
    body: input,
    signal,
  })
  return data
}
