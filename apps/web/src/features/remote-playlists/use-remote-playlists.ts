import { AppError, formatAppErrorMessage, toAppErrorState } from '@any-music/core'
import { onScopeDispose, shallowRef } from 'vue'

import { createRemotePlaylist, listRemotePlaylists } from '../../platform/remote-playlist-api'
import type { RemotePlaylistInput, RemotePlaylistSummary } from '../../platform/remote-playlist-api'

export function useRemotePlaylists() {
  const playlists = shallowRef<readonly RemotePlaylistSummary[]>([])
  const busy = shallowRef(false)
  const connected = shallowRef(false)
  const canCreate = shallowRef(false)
  const error = shallowRef('')
  let token: string | undefined
  let active: AbortController | undefined

  function disconnect(): void {
    active?.abort()
    active = undefined
    token = undefined
    playlists.value = []
    busy.value = connected.value = canCreate.value = false
    error.value = ''
  }

  async function connect(nextToken?: string): Promise<void> {
    disconnect()
    await run(async (request) => {
      const result = await listRemotePlaylists(nextToken, request.signal)
      if (active !== request) return
      token = nextToken
      playlists.value = result.playlists
      canCreate.value = result.canCreate
      connected.value = true
    })
  }

  async function create(input: RemotePlaylistInput): Promise<boolean> {
    if (!connected.value || !canCreate.value || busy.value) return false
    return run(async (request) => {
      const playlist = await createRemotePlaylist(token, input, request.signal)
      if (active === request) playlists.value = [...playlists.value, playlist]
    })
  }

  async function run(action: (request: AbortController) => Promise<void>): Promise<boolean> {
    const request = new AbortController()
    active = request
    busy.value = true
    error.value = ''
    try {
      await action(request)
      return active === request
    } catch (cause) {
      if (active === request) {
        if (
          cause instanceof AppError &&
          (cause.code === 'not-authenticated' || cause.code === 'access-denied')
        ) {
          disconnect()
        }
        error.value = formatAppErrorMessage(toAppErrorState(cause, 'network-error'))
      }
      return false
    } finally {
      if (active === request) {
        active = undefined
        busy.value = false
      }
    }
  }

  onScopeDispose(disconnect)
  return { playlists, busy, connected, canCreate, error, connect, disconnect, create }
}
