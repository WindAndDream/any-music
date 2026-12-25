import { formatAppErrorMessage, toAppErrorState } from '@any-music/core'
import type { AppErrorState, MusicSourcePlugin } from '@any-music/core'
import type { StableValueStorage } from '@any-music/music-workbench'
import { computed, readonly, shallowRef } from 'vue'
import type { ComputedRef, Ref } from 'vue'

import { createWebApiClient, type WebApiClient } from '../api/client'
import { importLibrary, type LibraryImportCounts } from '../api/library'
import type { WebRuntimeMode } from '../app/runtime-mode'
import {
  createHttpServerSourceGatewayPort,
  createServerReadOnlySourcePlugin,
} from '../features/music-sources/server-source-gateway'
import {
  inspectImportableBrowserLibrary,
  type LocalLibraryImportCounts,
  type LocalLibraryImportInspection,
} from './library-serialization'
import {
  createServerPlaylistCoverCache,
  createWebStandalonePlaylistCoverCache,
  type PlaylistCoverCache,
} from './playlist-cover-cache'
import { createServerStorageBridge, type ServerStorageBridge } from './server-storage-bridge'
import { createEphemeralMemoryStorage, webStorage } from './web-storage'

export type LocalLibraryImportSummary =
  | { status: 'absent' }
  | { status: 'blocked'; reason: string }
  | { status: 'ready'; counts: LocalLibraryImportCounts }

export type WebConnectionStatus =
  | 'standalone'
  | 'disconnected'
  | 'connecting'
  | 'connected'
  | 'error'

export interface WebSessionStoreOptions {
  runtimeMode: WebRuntimeMode
  baseUrl?: string | URL
  onStorageActivated?: (storage: StableValueStorage) => void
}

export interface WebSessionStore {
  readonly runtimeMode: WebRuntimeMode
  readonly status: Readonly<Ref<WebConnectionStatus>>
  readonly isConnected: ComputedRef<boolean>
  readonly busy: ComputedRef<boolean>
  readonly importing: Readonly<Ref<boolean>>
  readonly pendingWrites: Readonly<Ref<number>>
  readonly syncErrorState: Readonly<Ref<AppErrorState | undefined>>
  readonly syncErrorMessage: ComputedRef<string>
  readonly isConflicted: Readonly<Ref<boolean>>
  readonly noticeMessage: Readonly<Ref<string>>
  readonly libraryRevision: Readonly<Ref<number | undefined>>
  readonly profileDisplayName: Readonly<Ref<string | undefined>>
  readonly localImport: ComputedRef<LocalLibraryImportSummary>
  readonly networkSummary: ComputedRef<string>
  getActiveStorage(): StableValueStorage
  getActivePlaylistCovers(): PlaylistCoverCache | undefined
  getActiveServerSources(): readonly MusicSourcePlugin[]
  connect(token?: string): Promise<boolean>
  disconnect(): void
  reloadFromServer(): Promise<boolean>
  importLocalLibrary(): Promise<LibraryImportCounts | undefined>
  refreshLocalImportInspection(): void
  dismissSyncError(): void
  dismissNotice(): void
  flushPendingWrites(): Promise<void>
  dispose(): void
}

async function discoverReadOnlyServerSources(
  client: WebApiClient,
  signal: AbortSignal,
): Promise<readonly MusicSourcePlugin[]> {
  try {
    const gateway = createHttpServerSourceGatewayPort(client)
    const descriptors = await gateway.listSources(signal)
    return descriptors.map((descriptor) => createServerReadOnlySourcePlugin(descriptor, gateway))
  } catch (cause) {
    if (signal.aborted) throw cause
    const errorState = toAppErrorState(cause, 'network-error')
    if (errorState.code === 'not-authenticated') throw cause
    return []
  }
}

/**
 * In-memory Web server session & storage lifecycle owner.
 * Bearer tokens stay strictly inside this closure and are never written to localStorage.
 */
export function createWebSessionStore(options: WebSessionStoreOptions): WebSessionStore {
  const { runtimeMode, baseUrl } = options
  const status = shallowRef<WebConnectionStatus>(
    runtimeMode === 'standalone' ? 'standalone' : 'disconnected',
  )
  const importing = shallowRef(false)
  const pendingWrites = shallowRef(0)
  const syncErrorState = shallowRef<AppErrorState | undefined>(undefined)
  const isConflicted = shallowRef(false)
  const noticeMessage = shallowRef('')
  const libraryRevision = shallowRef<number | undefined>(undefined)
  const profileDisplayName = shallowRef<string | undefined>(undefined)
  const localImportInspection = shallowRef<LocalLibraryImportInspection>(
    runtimeMode === 'standalone' ? { status: 'absent' } : inspectImportableBrowserLibrary(),
  )
  const localImport = computed<LocalLibraryImportSummary>(() => {
    const current = localImportInspection.value
    if (current.status === 'ready') {
      return { status: 'ready', counts: current.counts }
    }
    return current
  })

  let token: string | undefined
  let activeRequest: AbortController | undefined
  let bridge: ServerStorageBridge | undefined
  let activeStorage: StableValueStorage =
    runtimeMode === 'standalone' ? webStorage : createEphemeralMemoryStorage()
  let activePlaylistCovers: PlaylistCoverCache | undefined =
    runtimeMode === 'standalone' ? createWebStandalonePlaylistCoverCache() : undefined
  let activeServerSources: readonly MusicSourcePlugin[] = []
  let generation = 0

  const isConnected = computed(() => status.value === 'connected')
  const busy = computed(() => status.value === 'connecting' || importing.value)
  const syncErrorMessage = computed(() =>
    syncErrorState.value ? formatAppErrorMessage(syncErrorState.value) : '',
  )
  const networkSummary = computed(() => {
    if (runtimeMode === 'standalone') return '纯静态浏览器存储'
    if (status.value === 'connecting') return '正在连接服务端…'
    if (status.value === 'connected') {
      return runtimeMode === 'local-service' ? '本机 SQLite 已连接' : '远程服务已连接'
    }
    if (status.value === 'error') {
      return runtimeMode === 'local-service' ? '本机服务连接异常' : '远程服务连接异常'
    }
    return runtimeMode === 'local-service' ? '本机 SQLite 未连接' : '远程服务未连接'
  })

  function teardownBridge(): void {
    activeRequest?.abort()
    activeRequest = undefined
    bridge?.dispose()
    bridge = undefined
    if (runtimeMode !== 'standalone') {
      void activePlaylistCovers?.dispose()
      activePlaylistCovers = undefined
    }
    activeServerSources = []
    pendingWrites.value = 0
  }

  function refreshLocalImportInspection(): void {
    localImportInspection.value =
      runtimeMode === 'standalone' ? { status: 'absent' } : inspectImportableBrowserLibrary()
  }

  function buildBridgeForGeneration(
    expectedGeneration: number,
    scopedToken: string | undefined,
  ): {
    client: ReturnType<typeof createWebApiClient>
    nextBridge: ServerStorageBridge
  } {
    const client = createWebApiClient({
      baseUrl,
      getToken: () => (generation === expectedGeneration ? scopedToken : undefined),
    })
    const nextBridge = createServerStorageBridge({
      client,
      onSyncError(error) {
        if (generation !== expectedGeneration) return
        syncErrorState.value = error
        if (error.code === 'conflict') {
          isConflicted.value = true
        }
      },
      onSyncSuccess() {
        if (generation !== expectedGeneration || isConflicted.value) return
        syncErrorState.value = undefined
      },
      onAuthExpired(error) {
        if (generation !== expectedGeneration) return
        disconnectInternal(error)
      },
      onPendingChange(count) {
        if (generation !== expectedGeneration) return
        pendingWrites.value = count
      },
      onRevisionChange(revision) {
        if (generation !== expectedGeneration) return
        libraryRevision.value = revision
      },
    })
    return { client, nextBridge }
  }

  function disconnectInternal(authError?: AppErrorState): void {
    generation += 1
    teardownBridge()
    token = undefined
    isConflicted.value = false
    importing.value = false
    libraryRevision.value = undefined
    profileDisplayName.value = undefined
    noticeMessage.value = ''
    syncErrorState.value = authError
    status.value = runtimeMode === 'standalone' ? 'standalone' : 'disconnected'
    activeStorage = runtimeMode === 'standalone' ? webStorage : createEphemeralMemoryStorage()
    options.onStorageActivated?.(activeStorage)
  }

  async function connect(nextToken?: string): Promise<boolean> {
    if (runtimeMode === 'standalone') return false
    const trimmedToken = runtimeMode === 'remote-service' ? nextToken?.trim() : undefined
    if (runtimeMode === 'remote-service' && !trimmedToken) {
      syncErrorState.value = toAppErrorState(
        new Error('请输入服务访问令牌。'),
        'invalid-input',
        '请输入服务访问令牌。',
      )
      return false
    }

    generation += 1
    const currentGen = generation
    teardownBridge()
    token = undefined
    isConflicted.value = false
    syncErrorState.value = undefined
    noticeMessage.value = ''
    status.value = 'connecting'

    const controller = new AbortController()
    activeRequest = controller
    const { client, nextBridge } = buildBridgeForGeneration(currentGen, trimmedToken)
    const nextCovers = createServerPlaylistCoverCache(client)

    try {
      const [snapshot, discoveredSources] = await Promise.all([
        nextBridge.hydrate(controller.signal),
        discoverReadOnlyServerSources(client, controller.signal),
      ])
      if (generation !== currentGen) {
        nextBridge.dispose()
        void nextCovers.dispose()
        return false
      }
      activeRequest = undefined
      token = trimmedToken
      bridge = nextBridge
      activeStorage = nextBridge
      activePlaylistCovers = nextCovers
      activeServerSources = discoveredSources
      libraryRevision.value = snapshot.revision
      profileDisplayName.value = snapshot.profile.displayName
      status.value = 'connected'
      refreshLocalImportInspection()
      options.onStorageActivated?.(nextBridge)
      return true
    } catch (cause) {
      nextBridge.dispose()
      void nextCovers.dispose()
      if (generation !== currentGen) return false
      activeRequest = undefined
      const errorState = toAppErrorState(cause, 'network-error', '无法连接服务端。')
      if (errorState.code === 'operation-cancelled') {
        status.value = 'disconnected'
        return false
      }
      syncErrorState.value = errorState
      status.value =
        errorState.code === 'not-authenticated' || errorState.code === 'access-denied'
          ? 'disconnected'
          : 'error'
      return false
    }
  }

  async function reloadFromServer(): Promise<boolean> {
    if (runtimeMode === 'standalone') return false
    const currentToken = token
    const ok = await connect(currentToken)
    if (ok) {
      noticeMessage.value = '已从服务端重新加载最新资料库。'
    }
    return ok
  }

  async function importLocalLibrary(): Promise<LibraryImportCounts | undefined> {
    if (runtimeMode === 'standalone' || status.value !== 'connected' || importing.value) {
      return undefined
    }
    refreshLocalImportInspection()
    const inspection = localImportInspection.value
    if (inspection.status !== 'ready') return undefined

    const currentGen = generation
    const currentToken = token
    importing.value = true
    syncErrorState.value = undefined
    noticeMessage.value = ''

    const controller = new AbortController()
    activeRequest = controller
    const client = createWebApiClient({
      baseUrl,
      getToken: () => (generation === currentGen ? currentToken : undefined),
    })

    try {
      await bridge?.flush()
      if (generation !== currentGen) return undefined
      const result = await importLibrary(client, inspection.payload, controller.signal)
      if (generation !== currentGen) return undefined

      // Re-hydrate authoritative server snapshot after atomic import.
      const { client: nextClient, nextBridge } = buildBridgeForGeneration(currentGen, currentToken)
      const nextCovers = createServerPlaylistCoverCache(nextClient)
      const [snapshot, discoveredSources] = await Promise.all([
        nextBridge.hydrate(controller.signal),
        discoverReadOnlyServerSources(nextClient, controller.signal),
      ])
      if (generation !== currentGen) {
        nextBridge.dispose()
        void nextCovers.dispose()
        return undefined
      }
      bridge?.dispose()
      void activePlaylistCovers?.dispose()
      bridge = nextBridge
      activeStorage = nextBridge
      activePlaylistCovers = nextCovers
      activeServerSources = discoveredSources
      activeRequest = undefined
      libraryRevision.value = snapshot.revision
      profileDisplayName.value = snapshot.profile.displayName
      isConflicted.value = false
      noticeMessage.value = `已导入 ${result.imported.tracks} 首曲目、${result.imported.playlists} 个歌单、${result.imported.history} 条播放历史。`
      options.onStorageActivated?.(nextBridge)
      return result.imported
    } catch (cause) {
      if (generation !== currentGen) return undefined
      activeRequest = undefined
      const errorState = toAppErrorState(cause, 'storage-write-failed', '导入本地资料库失败。')
      if (errorState.code === 'not-authenticated') {
        disconnectInternal(errorState)
      } else if (errorState.code !== 'operation-cancelled') {
        syncErrorState.value = errorState
      }
      return undefined
    } finally {
      if (generation === currentGen) {
        importing.value = false
      }
    }
  }

  return {
    runtimeMode,
    status: readonly(status),
    isConnected,
    busy,
    importing: readonly(importing),
    pendingWrites: readonly(pendingWrites),
    syncErrorState: readonly(syncErrorState),
    syncErrorMessage,
    isConflicted: readonly(isConflicted),
    noticeMessage: readonly(noticeMessage),
    libraryRevision: readonly(libraryRevision),
    profileDisplayName: readonly(profileDisplayName),
    localImport,
    networkSummary,
    getActiveStorage: () => activeStorage,
    getActivePlaylistCovers: () => activePlaylistCovers,
    getActiveServerSources: () => activeServerSources,
    connect,
    disconnect: () => disconnectInternal(),
    reloadFromServer,
    importLocalLibrary,
    refreshLocalImportInspection,
    dismissSyncError() {
      syncErrorState.value = undefined
    },
    dismissNotice() {
      noticeMessage.value = ''
    },
    async flushPendingWrites(): Promise<void> {
      await bridge?.flush()
    },
    dispose(): void {
      generation += 1
      teardownBridge()
      void activePlaylistCovers?.dispose()
      activePlaylistCovers = undefined
      token = undefined
    },
  }
}
