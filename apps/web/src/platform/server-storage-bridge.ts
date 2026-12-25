import { toAppErrorState } from '@any-music/core'
import type {
  AppErrorState,
  CustomTrackDefinition,
  LibraryTrackRecord,
  LocalMusicLibrarySnapshot,
  MusicPlaylist,
  PlaybackHistoryEntry,
} from '@any-music/core'
import type { StableValueStorage } from '@any-music/music-workbench'
import { LOCAL_MUSIC_LIBRARY_STORAGE_KEY } from '@any-music/music-workbench/storage'

import type { WebApiClient } from '../api/client'
import {
  clearHistory,
  deleteNamespaceEntry,
  deleteTrack,
  getLibrarySnapshot,
  listNamespace,
  putNamespaceEntry,
  type ServerLibrarySnapshot,
  updateLibrarySettings,
  upsertHistory,
  upsertTrack,
} from '../api/library'
import {
  createPlaylist,
  deletePlaylist,
  reorderPlaylists,
  replacePlaylistTracks,
  updatePlaylist,
} from '../api/playlists'
import {
  toLocalLibrarySnapshot,
  toUpsertHistoryPayload,
  toUpsertTrackPayload,
} from './library-serialization'

const WORKBENCH_NAMESPACE = 'workbench'

export interface ServerStorageBridgeOptions {
  client: WebApiClient
  onSyncError?: (error: AppErrorState) => void
  onSyncSuccess?: () => void
  onAuthExpired?: (error: AppErrorState) => void
  onPendingChange?: (pendingCount: number) => void
  onRevisionChange?: (revision: number) => void
}

export interface ServerStorageBridge extends StableValueStorage {
  hydrate(signal?: AbortSignal): Promise<ServerLibrarySnapshot>
  flush(): Promise<void>
  dispose(): void
  getLibraryRevision(): number
  isConflicted(): boolean
  isDisposed(): boolean
}

function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

function isJsonEqual(left: unknown, right: unknown): boolean {
  return JSON.stringify(left) === JSON.stringify(right)
}

function sameStringOrder(left: readonly string[], right: readonly string[]): boolean {
  return left.length === right.length && left.every((item, index) => item === right[index])
}

/**
 * Topologically order custom track IDs so dependencies precede dependents.
 */
function orderCustomTrackIds(
  ids: readonly string[],
  customById: ReadonlyMap<string, CustomTrackDefinition>,
): string[] {
  const idSet = new Set(ids)
  const visited = new Set<string>()
  const result: string[] = []

  function visit(id: string): void {
    if (visited.has(id) || !idSet.has(id)) return
    visited.add(id)
    const definition = customById.get(id)
    if (definition) {
      for (const segment of definition.recipe) {
        if (idSet.has(segment.sourceTrackId)) {
          visit(segment.sourceTrackId)
        }
      }
    }
    result.push(id)
  }

  for (const id of ids) visit(id)
  return result
}

function isTrackRecordEqual(
  committed: LibraryTrackRecord | undefined,
  desired: LibraryTrackRecord,
  committedCustom: CustomTrackDefinition | undefined,
  desiredCustom: CustomTrackDefinition | undefined,
): boolean {
  if (!committed) return false
  return isJsonEqual(
    toUpsertTrackPayload(committed, committedCustom),
    toUpsertTrackPayload(desired, desiredCustom),
  )
}

function isHistoryEntryEqual(
  committed: PlaybackHistoryEntry | undefined,
  desired: PlaybackHistoryEntry,
): boolean {
  if (!committed) return false
  return isJsonEqual(toUpsertHistoryPayload(committed), toUpsertHistoryPayload(desired))
}

/**
 * Server-authoritative storage adapter for `WorkbenchRuntime.storage`.
 *
 * Hydrates authoritative library + workbench namespaces before mount so Classic
 * keeps synchronous reads, then diffs and serializes writes onto fine-grained
 * REST endpoints with optimistic revision checks.
 */
export function createServerStorageBridge(
  options: ServerStorageBridgeOptions,
): ServerStorageBridge {
  const { client } = options
  const mirror = new Map<string, unknown>()
  const committedNamespaces = new Map<string, unknown>()
  const namespaceRevisions = new Map<string, number>()
  const playlistRevisions = new Map<string, number>()
  const localToServerPlaylistId = new Map<string, string>()

  let committedLibrary: LocalMusicLibrarySnapshot | undefined
  let libraryRevision = 0
  let libraryRevisionKnown = false
  let disposed = false
  let conflicted = false
  let authExpired = false
  let activeController: AbortController | undefined

  const dirtyKeys = new Set<string>()
  const removedNamespaceKeys = new Set<string>()
  let writeChain: Promise<void> = Promise.resolve()
  let flushScheduled = false
  let pendingOperations = 0

  function setPendingDelta(delta: number): void {
    pendingOperations = Math.max(0, pendingOperations + delta)
    options.onPendingChange?.(pendingOperations)
  }

  function resolveServerPlaylistId(localId: string): string {
    return localToServerPlaylistId.get(localId) ?? localId
  }

  function updateLibraryRevision(next: number): void {
    libraryRevision = next
    libraryRevisionKnown = true
    options.onRevisionChange?.(next)
  }

  async function hydrate(signal?: AbortSignal): Promise<ServerLibrarySnapshot> {
    if (disposed) {
      throw toAppErrorState(new Error('Bridge disposed'), 'operation-cancelled')
    }
    const controller = new AbortController()
    activeController = controller
    const combined = signal ? AbortSignal.any([signal, controller.signal]) : controller.signal

    try {
      const [libraryResult, namespaceResult] = await Promise.all([
        getLibrarySnapshot(client, { signal: combined }),
        listNamespace(client, WORKBENCH_NAMESPACE, combined),
      ])
      if (libraryResult.notModified) {
        throw new Error('Unexpected 304 without If-None-Match')
      }
      const serverSnapshot = libraryResult.snapshot
      const localSnapshot = toLocalLibrarySnapshot(serverSnapshot)

      mirror.clear()
      committedNamespaces.clear()
      namespaceRevisions.clear()
      playlistRevisions.clear()
      localToServerPlaylistId.clear()

      mirror.set(LOCAL_MUSIC_LIBRARY_STORAGE_KEY, cloneJson(localSnapshot))
      committedLibrary = cloneJson(localSnapshot)
      updateLibraryRevision(serverSnapshot.revision)
      for (const playlist of serverSnapshot.playlists) {
        playlistRevisions.set(playlist.id, playlist.revision)
      }

      for (const entry of namespaceResult.entries) {
        mirror.set(entry.key, cloneJson(entry.value))
        committedNamespaces.set(entry.key, cloneJson(entry.value))
        namespaceRevisions.set(entry.key, entry.revision)
      }

      conflicted = false
      authExpired = false
      return serverSnapshot
    } finally {
      if (activeController === controller) activeController = undefined
    }
  }

  function scheduleFlush(): void {
    if (flushScheduled || disposed || conflicted || authExpired) return
    flushScheduled = true
    setPendingDelta(1)
    writeChain = writeChain
      .then(async () => {
        flushScheduled = false
        await drainDirtyKeys()
      })
      .finally(() => {
        setPendingDelta(-1)
      })
  }

  const canContinue = () => !disposed && !conflicted && !authExpired

  async function drainDirtyKeys(): Promise<void> {
    while (canContinue()) {
      const nextLibraryDirty = dirtyKeys.has(LOCAL_MUSIC_LIBRARY_STORAGE_KEY)
      let keyToSync: string | undefined
      if (nextLibraryDirty) {
        keyToSync = LOCAL_MUSIC_LIBRARY_STORAGE_KEY
      } else {
        keyToSync = dirtyKeys.values().next().value
      }
      if (!keyToSync) break
      dirtyKeys.delete(keyToSync)

      const controller = new AbortController()
      activeController = controller
      try {
        if (keyToSync === LOCAL_MUSIC_LIBRARY_STORAGE_KEY) {
          const desired = mirror.get(LOCAL_MUSIC_LIBRARY_STORAGE_KEY) as
            | LocalMusicLibrarySnapshot
            | undefined
          if (desired && committedLibrary) {
            // eslint-disable-next-line no-await-in-loop -- serialized writes preserve server revision ordering
            await syncLibrarySnapshot(cloneJson(desired), controller.signal)
          }
        } else if (removedNamespaceKeys.delete(keyToSync)) {
          // eslint-disable-next-line no-await-in-loop -- serialized writes preserve server revision ordering
          await syncNamespaceDelete(keyToSync, controller.signal)
        } else if (mirror.has(keyToSync)) {
          // eslint-disable-next-line no-await-in-loop -- serialized writes preserve server revision ordering
          await syncNamespacePut(keyToSync, cloneJson(mirror.get(keyToSync)), controller.signal)
        }
        if (!disposed && !conflicted && !authExpired) {
          options.onSyncSuccess?.()
        }
      } catch (cause) {
        if (disposed || controller.signal.aborted) break
        const errorState = toAppErrorState(cause, 'storage-write-failed', '服务端数据保存失败。')
        if (errorState.code === 'operation-cancelled') break
        if (errorState.code === 'not-authenticated') {
          authExpired = true
          options.onAuthExpired?.(errorState)
        } else if (errorState.code === 'conflict') {
          conflicted = true
          options.onSyncError?.(errorState)
        } else {
          options.onSyncError?.(errorState)
        }
        break
      } finally {
        if (activeController === controller) activeController = undefined
      }
    }
  }

  async function syncNamespacePut(key: string, value: unknown, signal: AbortSignal): Promise<void> {
    if (committedNamespaces.has(key) && isJsonEqual(committedNamespaces.get(key), value)) {
      return
    }
    const expectedRevision = namespaceRevisions.get(key)
    const saved = await putNamespaceEntry(
      client,
      WORKBENCH_NAMESPACE,
      key,
      {
        value,
        ...(expectedRevision !== undefined ? { expectedRevision } : {}),
      },
      signal,
    )
    committedNamespaces.set(key, cloneJson(value))
    namespaceRevisions.set(key, saved.revision)
  }

  async function syncNamespaceDelete(key: string, signal: AbortSignal): Promise<void> {
    if (!committedNamespaces.has(key)) return
    const expectedRevision = namespaceRevisions.get(key)
    await deleteNamespaceEntry(client, WORKBENCH_NAMESPACE, key, {
      expectedRevision,
      signal,
    })
    committedNamespaces.delete(key)
    namespaceRevisions.delete(key)
  }

  async function syncLibrarySnapshot(
    desired: LocalMusicLibrarySnapshot,
    signal: AbortSignal,
  ): Promise<void> {
    const committed = committedLibrary!

    // 1. Settings & user display name.
    const settingsPatch: { historyLimit?: number; displayName?: string } = {}
    if (desired.settings.historyLimit !== committed.settings.historyLimit) {
      settingsPatch.historyLimit = desired.settings.historyLimit
    }
    if (desired.profile.displayName !== committed.profile.displayName) {
      settingsPatch.displayName = desired.profile.displayName
    }
    if (settingsPatch.historyLimit !== undefined || settingsPatch.displayName !== undefined) {
      const updated = await updateLibrarySettings(client, settingsPatch, signal)
      committed.profile = { ...updated.profile }
      committed.settings = { ...updated.settings }
      updateLibraryRevision(updated.libraryRevision)
    }

    const committedTracksById = new Map(committed.tracks.map((record) => [record.track.id, record]))
    const committedCustomById = new Map(
      committed.customTracks.map((definition) => [definition.trackId, definition]),
    )
    const desiredTracksById = new Map(desired.tracks.map((record) => [record.track.id, record]))
    const desiredCustomById = new Map(
      desired.customTracks.map((definition) => [definition.trackId, definition]),
    )

    // 2. Upsert new or changed leaf tracks before custom tracks / playlists / history.
    /* eslint-disable no-await-in-loop -- strict dependency and revision order across sequential REST commits */
    for (const record of desired.tracks) {
      if (record.track.source.mediaKind === 'custom') continue
      const existing = committedTracksById.get(record.track.id)
      if (isTrackRecordEqual(existing, record, undefined, undefined)) continue
      const saved = await upsertTrack(client, record.track.id, toUpsertTrackPayload(record), signal)
      committedTracksById.set(record.track.id, {
        ...record,
        addedAtMs: saved.track.addedAtMs,
        updatedAtMs: saved.track.updatedAtMs,
      })
      committed.tracks = [...committedTracksById.values()]
      updateLibraryRevision(saved.libraryRevision)
    }

    // 3. Upsert new or changed custom tracks in dependency order.
    const customIdsToUpsert = orderCustomTrackIds(
      desired.tracks
        .filter((record) => record.track.source.mediaKind === 'custom')
        .map((record) => record.track.id),
      desiredCustomById,
    )
    for (const trackId of customIdsToUpsert) {
      const record = desiredTracksById.get(trackId)
      const definition = desiredCustomById.get(trackId)
      if (!record || !definition) continue
      const existing = committedTracksById.get(trackId)
      const existingCustom = committedCustomById.get(trackId)
      if (isTrackRecordEqual(existing, record, existingCustom, definition)) continue
      const saved = await upsertTrack(
        client,
        trackId,
        toUpsertTrackPayload(record, definition),
        signal,
      )
      committedTracksById.set(trackId, {
        ...record,
        addedAtMs: saved.track.addedAtMs,
        updatedAtMs: saved.track.updatedAtMs,
      })
      committedCustomById.set(trackId, cloneJson(definition))
      committed.tracks = [...committedTracksById.values()]
      committed.customTracks = [...committedCustomById.values()]
      updateLibraryRevision(saved.libraryRevision)
    }

    // 4. Delete removed playlists.
    const desiredPlaylistIds = new Set(desired.playlists.map((playlist) => playlist.id))
    const committedPlaylistsByLocalId = new Map<string, MusicPlaylist>(
      committed.playlists.map((playlist) => [playlist.id, playlist]),
    )
    const playlistsToDelete = committed.playlists.filter(
      (playlist) => !desiredPlaylistIds.has(playlist.id),
    )
    for (const committedPlaylist of playlistsToDelete) {
      const serverId = resolveServerPlaylistId(committedPlaylist.id)
      const expectedRevision = playlistRevisions.get(serverId)
      const deleted = await deletePlaylist(client, serverId, { expectedRevision, signal })
      committedPlaylistsByLocalId.delete(committedPlaylist.id)
      playlistRevisions.delete(serverId)
      localToServerPlaylistId.delete(committedPlaylist.id)
      committed.playlists = committed.playlists.filter(
        (playlist) => playlist.id !== committedPlaylist.id,
      )
      updateLibraryRevision(deleted.libraryRevision)
    }

    // 5. Create new playlists.
    for (const desiredPlaylist of desired.playlists) {
      if (committedPlaylistsByLocalId.has(desiredPlaylist.id)) continue
      const created = await createPlaylist(
        client,
        {
          name: desiredPlaylist.name,
          description: desiredPlaylist.description ?? '',
        },
        signal,
      )
      const serverId = created.playlist.id
      if (serverId !== desiredPlaylist.id) {
        localToServerPlaylistId.set(desiredPlaylist.id, serverId)
      }
      playlistRevisions.set(serverId, created.revision)
      // `POST /api/v1/playlists` bumps library_revision without returning it.
      libraryRevisionKnown = false
      const committedEntry: MusicPlaylist = {
        id: desiredPlaylist.id,
        name: created.playlist.name,
        description: created.playlist.description,
        coverId: undefined,
        trackIds: [],
        createdAtMs: created.playlist.createdAtMs,
        updatedAtMs: created.playlist.createdAtMs,
      }
      committedPlaylistsByLocalId.set(desiredPlaylist.id, committedEntry)
      committed.playlists = [...committed.playlists, committedEntry]
    }

    // 6. Patch modified playlist metadata (name / description / coverId).
    for (const desiredPlaylist of desired.playlists) {
      const committedPlaylist = committedPlaylistsByLocalId.get(desiredPlaylist.id)
      if (!committedPlaylist) continue
      const patch: {
        name?: string
        description?: string | null
        coverId?: string | null
        expectedRevision?: number
      } = {}
      if (desiredPlaylist.name !== committedPlaylist.name) {
        patch.name = desiredPlaylist.name
      }
      const nextDesc = desiredPlaylist.description ?? null
      const prevDesc = committedPlaylist.description ?? null
      if (nextDesc !== prevDesc) {
        patch.description = nextDesc
      }
      const nextCover = desiredPlaylist.coverId ?? null
      const prevCover = committedPlaylist.coverId ?? null
      if (nextCover !== prevCover) {
        patch.coverId = nextCover
      }
      if (
        patch.name === undefined &&
        patch.description === undefined &&
        patch.coverId === undefined
      ) {
        continue
      }
      const serverId = resolveServerPlaylistId(desiredPlaylist.id)
      const expectedRevision = playlistRevisions.get(serverId)
      if (expectedRevision !== undefined) patch.expectedRevision = expectedRevision

      const updated = await updatePlaylist(client, serverId, patch, signal)
      playlistRevisions.set(serverId, updated.playlist.revision)
      updateLibraryRevision(updated.libraryRevision)
      const nextCommitted: MusicPlaylist = {
        ...committedPlaylist,
        name: updated.playlist.name,
        description: updated.playlist.description,
        coverId: updated.playlist.coverId,
        updatedAtMs: updated.playlist.updatedAtMs,
      }
      committedPlaylistsByLocalId.set(desiredPlaylist.id, nextCommitted)
      committed.playlists = committed.playlists.map((item) =>
        item.id === desiredPlaylist.id ? nextCommitted : item,
      )
    }

    // 7. Replace modified playlist track lists.
    for (const desiredPlaylist of desired.playlists) {
      const committedPlaylist = committedPlaylistsByLocalId.get(desiredPlaylist.id)
      if (!committedPlaylist) continue
      if (sameStringOrder(committedPlaylist.trackIds, desiredPlaylist.trackIds)) continue
      const serverId = resolveServerPlaylistId(desiredPlaylist.id)
      const expectedRevision = playlistRevisions.get(serverId)
      const updated = await replacePlaylistTracks(
        client,
        serverId,
        {
          trackIds: [...desiredPlaylist.trackIds],
          ...(expectedRevision !== undefined ? { expectedRevision } : {}),
        },
        signal,
      )
      playlistRevisions.set(serverId, updated.playlist.revision)
      updateLibraryRevision(updated.libraryRevision)
      const nextCommitted: MusicPlaylist = {
        ...committedPlaylist,
        trackIds: [...updated.playlist.trackIds],
        updatedAtMs: updated.playlist.updatedAtMs,
      }
      committedPlaylistsByLocalId.set(desiredPlaylist.id, nextCommitted)
      committed.playlists = committed.playlists.map((item) =>
        item.id === desiredPlaylist.id ? nextCommitted : item,
      )
    }

    // 8. Reorder playlists if sequence changed.
    const desiredOrderLocalIds = desired.playlists.map((playlist) => playlist.id)
    const committedOrderLocalIds = committed.playlists.map((playlist) => playlist.id)
    if (
      desiredOrderLocalIds.length > 0 &&
      !sameStringOrder(committedOrderLocalIds, desiredOrderLocalIds)
    ) {
      const desiredServerIds = desiredOrderLocalIds.map(resolveServerPlaylistId)
      const reordered = await reorderPlaylists(
        client,
        {
          playlistIds: desiredServerIds,
          ...(libraryRevisionKnown ? { expectedLibraryRevision: libraryRevision } : {}),
        },
        signal,
      )
      updateLibraryRevision(reordered.libraryRevision)
      committed.playlists = desiredOrderLocalIds
        .map((id) => committedPlaylistsByLocalId.get(id))
        .filter((playlist): playlist is MusicPlaylist => Boolean(playlist))
    }

    // 9. Update or clear playback history.
    const committedHistoryByTrackId = new Map(
      committed.history.map((entry) => [entry.trackId, entry]),
    )
    if (desired.history.length === 0 && committed.history.length > 0) {
      const cleared = await clearHistory(client, signal)
      committed.history = []
      updateLibraryRevision(cleared.libraryRevision)
    } else if (desired.history.length > 0) {
      for (const entry of desired.history) {
        const existing = committedHistoryByTrackId.get(entry.trackId)
        if (isHistoryEntryEqual(existing, entry)) continue
        const { trackId: _trackId, ...payload } = toUpsertHistoryPayload(entry)
        const saved = await upsertHistory(client, entry.trackId, payload, signal)
        committedHistoryByTrackId.set(entry.trackId, { ...saved.entry })
        updateLibraryRevision(saved.libraryRevision)
      }
      committed.history = desired.history.map(
        (entry) => committedHistoryByTrackId.get(entry.trackId) ?? entry,
      )
    }

    // 10. Delete removed tracks (custom tracks in reverse dependency order, then leaf tracks).
    const removedTrackIds = committed.tracks
      .map((record) => record.track.id)
      .filter((trackId) => !desiredTracksById.has(trackId))
    if (removedTrackIds.length > 0) {
      const removedCustom = orderCustomTrackIds(
        removedTrackIds.filter((id) => committedCustomById.has(id)),
        committedCustomById,
      ).toReversed()
      const removedLeaf = removedTrackIds.filter((id) => !committedCustomById.has(id))
      for (const trackId of [...removedCustom, ...removedLeaf]) {
        const deleted = await deleteTrack(client, trackId, signal)
        committedTracksById.delete(trackId)
        committedCustomById.delete(trackId)
        committed.tracks = [...committedTracksById.values()]
        committed.customTracks = [...committedCustomById.values()]
        committed.history = committed.history.filter((entry) => entry.trackId !== trackId)
        updateLibraryRevision(deleted.libraryRevision)
      }
    }
    /* eslint-enable no-await-in-loop */
  }

  return {
    hydrate,
    async flush(): Promise<void> {
      await writeChain
    },
    dispose(): void {
      if (disposed) return
      disposed = true
      activeController?.abort()
      activeController = undefined
      dirtyKeys.clear()
      removedNamespaceKeys.clear()
      mirror.clear()
      committedNamespaces.clear()
      namespaceRevisions.clear()
      playlistRevisions.clear()
      localToServerPlaylistId.clear()
      committedLibrary = undefined
    },
    getLibraryRevision: () => libraryRevision,
    isConflicted: () => conflicted,
    isDisposed: () => disposed,
    read<T>(key: string, fallback?: T): T | undefined {
      if (!mirror.has(key)) return fallback
      return cloneJson(mirror.get(key)) as T
    },
    write(key: string, value: unknown): void {
      if (disposed) return
      const snapshot = cloneJson(value)
      if (
        key !== LOCAL_MUSIC_LIBRARY_STORAGE_KEY &&
        mirror.has(key) &&
        isJsonEqual(mirror.get(key), snapshot)
      ) {
        return
      }
      mirror.set(key, snapshot)
      removedNamespaceKeys.delete(key)
      dirtyKeys.add(key)
      scheduleFlush()
    },
    remove(key: string): void {
      if (disposed) return
      mirror.delete(key)
      if (key !== LOCAL_MUSIC_LIBRARY_STORAGE_KEY && committedNamespaces.has(key)) {
        removedNamespaceKeys.add(key)
        dirtyKeys.add(key)
        scheduleFlush()
      }
    },
  }
}
