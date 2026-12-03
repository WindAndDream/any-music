import { AppError, sanitizeAppErrorState } from '@any-music/core'
import type { MusicPlaylist } from '@any-music/core'

export interface RemotePlaylistInput {
  name: string
  description?: string
}

export type RemotePlaylistSummary = Pick<
  MusicPlaylist,
  'id' | 'name' | 'description' | 'createdAtMs'
>

interface RemotePlaylistList {
  playlists: RemotePlaylistSummary[]
  canCreate: boolean
}

export function listRemotePlaylists(
  token: string | undefined,
  signal: AbortSignal,
): Promise<RemotePlaylistList> {
  return request(token, signal)
}

export async function createRemotePlaylist(
  token: string | undefined,
  input: RemotePlaylistInput,
  signal: AbortSignal,
): Promise<RemotePlaylistSummary> {
  const { playlist } = await request<{ playlist: RemotePlaylistSummary }>(token, signal, input)
  return playlist
}

async function request<T>(
  token: string | undefined,
  signal: AbortSignal,
  input?: RemotePlaylistInput,
): Promise<T> {
  if (!window.isSecureContext)
    throw new AppError('access-denied', '请通过 HTTPS 或本机回环地址打开远程歌单。')
  const endpoint = new URL('./api/v1/playlists', window.location.href)
  const headers = new Headers()
  if (token) headers.set('Authorization', `Bearer ${token}`)
  if (input) headers.set('Content-Type', 'application/json')

  let response: Response
  try {
    response = await fetch(endpoint, {
      method: input ? 'POST' : 'GET',
      headers,
      body: input ? JSON.stringify(input) : undefined,
      signal: AbortSignal.any([signal, AbortSignal.timeout(15_000)]),
      credentials: 'omit',
      mode: 'same-origin',
      redirect: 'error',
      cache: 'no-store',
    })
  } catch (cause) {
    throw new AppError('network-error', '无法连接远程歌单服务。', { cause })
  }
  if (response.status === 401) throw new AppError('not-authenticated')
  if (response.status === 403) throw new AppError('access-denied')
  if (!response.headers.get('Content-Type')?.startsWith('application/json'))
    throw new AppError('network-error', '远程歌单服务未返回 JSON，请检查部署地址。')

  const data = (await response.json()) as T & { error?: unknown }
  if (!response.ok) {
    const error = sanitizeAppErrorState(data.error)
    throw new AppError(error?.code ?? 'network-error', error?.message)
  }
  return data
}
