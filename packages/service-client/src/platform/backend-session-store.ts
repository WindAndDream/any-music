import { formatAppErrorMessage, toAppErrorState } from '@any-music/core'
import type { AppErrorState } from '@any-music/core'
import type { StableValueStorage } from '@any-music/music-workbench'
import { computed, readonly, shallowRef } from 'vue'
import type { ComputedRef, Ref } from 'vue'

import {
  createFetchTransport,
  createServiceApiClient,
  type ServiceApiClient,
  type ServiceTransport,
} from '../api/client'
import { fetchHealth, type HealthResponse, type ServerRuntimeMode } from '../api/health'
import { importLibrary, type LibraryImportCounts } from '../api/library'
import { BackendAccountRuntime } from './backend-account-runtime'
import {
  inspectImportableLibraryValue,
  type LocalLibraryImportCounts,
  type LocalLibraryImportInspection,
} from './library-serialization'
import { createServerPlaylistCoverCache, type PlaylistCoverCache } from './playlist-cover-cache'
import {
  createEphemeralMemoryStorage,
  createServerStorageBridge,
  type ServerStorageBridge,
} from './server-storage-bridge'

export const DEFAULT_LOCAL_BACKEND_PORT = 8787
export const DEFAULT_LOCAL_BACKEND_PORT_SPAN = 20
export const DEFAULT_LOCAL_BACKEND_URL = `http://127.0.0.1:${DEFAULT_LOCAL_BACKEND_PORT}`

const LOCAL_DISCOVERY_TIMEOUT_MS = 600

export type BackendConnectionStatus = 'disconnected' | 'connecting' | 'connected' | 'error'

export interface BackendConnectionConfig {
  serverUrl: string
  token?: string
}

export interface BackendConfigStorage {
  read(): BackendConnectionConfig | undefined
  write(config: BackendConnectionConfig): void
}

export interface BackendSessionStoreOptions {
  defaultServerUrl: string
  allowServerUrlEdit?: boolean
  persistToken?: boolean
  autoDiscoverLocalPort?: boolean
  localPortFallbackSpan?: number
  transport?: ServiceTransport
  configStorage?: BackendConfigStorage
  selectionStorageKey?: string
  readImportableLocalLibrary?: () => unknown
  onSessionChanged?: () => void
}

function parseLoopbackDefaultPortUrl(
  rawUrl: string,
  span: number,
): { hostname: string; port: number } | undefined {
  try {
    const parsed = new URL(rawUrl)
    if (parsed.protocol !== 'http:') return undefined
    if (parsed.hostname !== '127.0.0.1' && parsed.hostname !== 'localhost') return undefined
    if (parsed.pathname !== '' && parsed.pathname !== '/') return undefined
    if (parsed.search || parsed.hash) return undefined
    const port = parsed.port ? Number(parsed.port) : 80
    if (
      !Number.isInteger(port) ||
      port < DEFAULT_LOCAL_BACKEND_PORT ||
      port >= DEFAULT_LOCAL_BACKEND_PORT + span
    ) {
      return undefined
    }
    return { hostname: parsed.hostname, port }
  } catch {
    return undefined
  }
}

async function discoverShiftedLocalBackend(options: {
  hostname: string
  excludePort: number
  span: number
  transport: ServiceTransport
  signal: AbortSignal
}): Promise<{ serverUrl: string; health: HealthResponse } | undefined> {
  const candidates: string[] = []
  for (let offset = 0; offset < options.span; offset += 1) {
    const port = DEFAULT_LOCAL_BACKEND_PORT + offset
    if (port === options.excludePort) continue
    candidates.push(`http://${options.hostname}:${port}`)
  }
  if (candidates.length === 0 || options.signal.aborted) return undefined

  const discoveryController = new AbortController()
  const onParentAbort = () => discoveryController.abort()
  options.signal.addEventListener('abort', onParentAbort, { once: true })

  try {
    return await new Promise<{ serverUrl: string; health: HealthResponse } | undefined>(
      (resolve) => {
        let settled = false
        let remaining = candidates.length

        const finish = (match?: { serverUrl: string; health: HealthResponse }) => {
          if (settled) return
          settled = true
          discoveryController.abort()
          resolve(match)
        }

        for (const candidateUrl of candidates) {
          void fetchHealth({
            baseUrl: candidateUrl,
            transport: options.transport,
            signal: discoveryController.signal,
            timeoutMs: LOCAL_DISCOVERY_TIMEOUT_MS,
          })
            .then((health) => {
              if (health.mode === 'local-service') {
                finish({ serverUrl: candidateUrl, health })
                return
              }
              remaining -= 1
              if (remaining === 0) finish(undefined)
            })
            .catch(() => {
              remaining -= 1
              if (remaining === 0) finish(undefined)
            })
        }
      },
    )
  } finally {
    options.signal.removeEventListener('abort', onParentAbort)
  }
}

export interface BackendSessionStore {
  readonly serverUrl: Readonly<Ref<string>>
  readonly allowServerUrlEdit: boolean
  readonly runtimeMode: Readonly<Ref<ServerRuntimeMode | undefined>>
  readonly status: Readonly<Ref<BackendConnectionStatus>>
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
  readonly localImport: ComputedRef<
    | { status: 'absent' }
    | { status: 'blocked'; reason: string }
    | { status: 'ready'; counts: LocalLibraryImportCounts }
  >
  readonly networkSummary: ComputedRef<string>
  readonly accountRuntime: BackendAccountRuntime
  getApiClient(): ServiceApiClient | undefined
  getActiveStorage(): StableValueStorage
  getActivePlaylistCovers(): PlaylistCoverCache | undefined
  connect(options?: { serverUrl?: string; token?: string }): Promise<boolean>
  disconnect(): void
  reloadFromServer(): Promise<boolean>
  importLocalLibrary(): Promise<LibraryImportCounts | undefined>
  refreshLocalImportInspection(): void
  dismissSyncError(): void
  dismissNotice(): void
  flushPendingWrites(): Promise<void>
  dispose(): void
}

export function createBackendSessionStore(
  options: BackendSessionStoreOptions,
): BackendSessionStore {
  const transport = options.transport ?? createFetchTransport()
  const savedConfig = options.configStorage?.read()
  const serverUrl = shallowRef(savedConfig?.serverUrl?.trim() || options.defaultServerUrl)
  const runtimeMode = shallowRef<ServerRuntimeMode | undefined>(undefined)
  const status = shallowRef<BackendConnectionStatus>('disconnected')
  const importing = shallowRef(false)
  const pendingWrites = shallowRef(0)
  const syncErrorState = shallowRef<AppErrorState | undefined>(undefined)
  const isConflicted = shallowRef(false)
  const noticeMessage = shallowRef('')
  const libraryRevision = shallowRef<number | undefined>(undefined)
  const profileDisplayName = shallowRef<string | undefined>(undefined)

  function inspectLocal(): LocalLibraryImportInspection {
    if (!options.readImportableLocalLibrary) return { status: 'absent' }
    try {
      return inspectImportableLibraryValue(options.readImportableLocalLibrary())
    } catch {
      return { status: 'blocked', reason: '无法读取本地资料库，请检查存储状态。' }
    }
  }

  const localImportInspection = shallowRef<LocalLibraryImportInspection>(inspectLocal())
  const localImport = computed(() => {
    const current = localImportInspection.value
    if (current.status === 'ready') return { status: 'ready' as const, counts: current.counts }
    return current
  })

  let token: string | undefined = options.persistToken ? savedConfig?.token : undefined
  let activeClient: ServiceApiClient | undefined
  let activeRequest: AbortController | undefined
  let bridge: ServerStorageBridge | undefined
  let activeStorage: StableValueStorage = createEphemeralMemoryStorage()
  let activePlaylistCovers: PlaylistCoverCache | undefined
  let generation = 0

  const accountRuntime = new BackendAccountRuntime({
    getClient: () => activeClient,
    selectionStorageKey: options.selectionStorageKey,
  })

  const isConnected = computed(() => status.value === 'connected')
  const busy = computed(() => status.value === 'connecting' || importing.value)
  const syncErrorMessage = computed(() =>
    syncErrorState.value ? formatAppErrorMessage(syncErrorState.value) : '',
  )
  const networkSummary = computed(() => {
    if (status.value === 'connecting') return '正在连接 Rust 后端服务…'
    if (status.value === 'connected') {
      return runtimeMode.value === 'local-service' ? '本机后端已连接' : '云端后端已连接'
    }
    if (status.value === 'error') return '后端服务连接异常'
    return '未连接后端服务'
  })

  function teardownBridge(): void {
    activeRequest?.abort()
    activeRequest = undefined
    bridge?.dispose()
    bridge = undefined
    void activePlaylistCovers?.dispose()
    activePlaylistCovers = undefined
    activeClient = undefined
    accountRuntime.clear()
    pendingWrites.value = 0
  }

  function refreshLocalImportInspection(): void {
    localImportInspection.value = inspectLocal()
  }

  function buildBridgeForGeneration(
    expectedGeneration: number,
    targetUrl: string,
    scopedToken: string | undefined,
  ): {
    client: ServiceApiClient
    nextBridge: ServerStorageBridge
  } {
    const client = createServiceApiClient({
      baseUrl: targetUrl,
      transport,
      getToken: () => (generation === expectedGeneration ? scopedToken : undefined),
    })
    const nextBridge = createServerStorageBridge({
      client,
      onSyncError(error) {
        if (generation !== expectedGeneration) return
        syncErrorState.value = error
        if (error.code === 'conflict') isConflicted.value = true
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
    status.value = 'disconnected'
    activeStorage = createEphemeralMemoryStorage()
    options.onSessionChanged?.()
  }

  async function connect(
    connectOptions: { serverUrl?: string; token?: string } = {},
  ): Promise<boolean> {
    const targetUrl = (connectOptions.serverUrl ?? serverUrl.value).trim()
    if (!targetUrl) {
      syncErrorState.value = toAppErrorState(
        new Error('请输入后端服务地址。'),
        'invalid-input',
        '请输入后端服务地址。',
      )
      return false
    }
    try {
      const parsed = new URL(targetUrl)
      if (!['http:', 'https:'].includes(parsed.protocol)) {
        throw new Error('后端地址必须为 http:// 或 https://。')
      }
    } catch {
      syncErrorState.value = toAppErrorState(
        new Error('后端地址格式无效，请输入完整的 http:// 或 https:// 地址。'),
        'invalid-input',
        '后端地址格式无效，请输入完整的 http:// 或 https:// 地址。',
      )
      return false
    }

    generation += 1
    const currentGen = generation
    teardownBridge()
    serverUrl.value = targetUrl
    isConflicted.value = false
    syncErrorState.value = undefined
    noticeMessage.value = ''
    status.value = 'connecting'

    const controller = new AbortController()
    activeRequest = controller

    try {
      let resolvedUrl = targetUrl
      let health: HealthResponse
      try {
        health = await fetchHealth({
          baseUrl: targetUrl,
          transport,
          signal: controller.signal,
        })
      } catch (primaryError) {
        if (generation !== currentGen) return false
        const primaryErrorState = toAppErrorState(
          primaryError,
          'network-error',
          '无法连接后端服务。',
        )
        const portSpan = Math.max(
          1,
          options.localPortFallbackSpan ?? DEFAULT_LOCAL_BACKEND_PORT_SPAN,
        )
        const loopback =
          options.autoDiscoverLocalPort &&
          primaryErrorState.code !== 'operation-cancelled' &&
          !controller.signal.aborted
            ? parseLoopbackDefaultPortUrl(targetUrl, portSpan)
            : undefined
        const canAutoDiscover =
          loopback !== undefined &&
          (connectOptions.serverUrl === undefined || loopback.port === DEFAULT_LOCAL_BACKEND_PORT)
        if (!canAutoDiscover) {
          throw primaryError
        }
        const discovered = await discoverShiftedLocalBackend({
          hostname: loopback.hostname,
          excludePort: loopback.port,
          span: portSpan,
          transport,
          signal: controller.signal,
        })
        if (generation !== currentGen) return false
        if (!discovered) {
          throw primaryError
        }
        resolvedUrl = discovered.serverUrl
        health = discovered.health
        serverUrl.value = resolvedUrl
      }
      if (generation !== currentGen) return false
      runtimeMode.value = health.mode

      const nextToken =
        health.mode === 'remote-service' ? (connectOptions.token ?? token)?.trim() : undefined
      if (health.mode === 'remote-service' && !nextToken) {
        activeRequest = undefined
        status.value = 'disconnected'
        syncErrorState.value = toAppErrorState(
          new Error('云端后端需要访问令牌（Bearer Token）。'),
          'not-authenticated',
          '云端后端需要访问令牌（Bearer Token）。',
        )
        return false
      }

      const { client, nextBridge } = buildBridgeForGeneration(currentGen, resolvedUrl, nextToken)
      const nextCovers = createServerPlaylistCoverCache(client)

      const snapshot = await nextBridge.hydrate(controller.signal)
      if (generation !== currentGen) {
        nextBridge.dispose()
        void nextCovers.dispose()
        return false
      }

      activeRequest = undefined
      token = nextToken
      activeClient = client
      bridge = nextBridge
      activeStorage = nextBridge
      activePlaylistCovers = nextCovers
      libraryRevision.value = snapshot.revision
      profileDisplayName.value = snapshot.profile.displayName

      await accountRuntime.refresh(controller.signal).catch(() => {})
      if (generation !== currentGen) return false

      status.value = 'connected'
      options.configStorage?.write({
        serverUrl: resolvedUrl,
        ...(options.persistToken && nextToken ? { token: nextToken } : {}),
      })
      refreshLocalImportInspection()
      options.onSessionChanged?.()
      return true
    } catch (cause) {
      if (generation !== currentGen) return false
      activeRequest = undefined
      const errorState = toAppErrorState(cause, 'network-error', '无法连接后端服务。')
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
    const ok = await connect({ serverUrl: serverUrl.value, token })
    if (ok) {
      noticeMessage.value = '已从后端服务重新加载最新数据。'
    }
    return ok
  }

  async function importLocalLibrary(): Promise<LibraryImportCounts | undefined> {
    if (status.value !== 'connected' || importing.value || !activeClient) return undefined
    refreshLocalImportInspection()
    const inspection = localImportInspection.value
    if (inspection.status !== 'ready') return undefined

    const currentGen = generation
    const currentToken = token
    const currentUrl = serverUrl.value
    importing.value = true
    syncErrorState.value = undefined
    noticeMessage.value = ''

    const controller = new AbortController()
    activeRequest = controller

    try {
      await bridge?.flush()
      if (generation !== currentGen) return undefined
      const result = await importLibrary(activeClient, inspection.payload, controller.signal)
      if (generation !== currentGen) return undefined

      const { client: nextClient, nextBridge } = buildBridgeForGeneration(
        currentGen,
        currentUrl,
        currentToken,
      )
      const nextCovers = createServerPlaylistCoverCache(nextClient)
      const snapshot = await nextBridge.hydrate(controller.signal)
      if (generation !== currentGen) {
        nextBridge.dispose()
        void nextCovers.dispose()
        return undefined
      }
      bridge?.dispose()
      void activePlaylistCovers?.dispose()
      activeClient = nextClient
      bridge = nextBridge
      activeStorage = nextBridge
      activePlaylistCovers = nextCovers
      activeRequest = undefined
      libraryRevision.value = snapshot.revision
      profileDisplayName.value = snapshot.profile.displayName
      isConflicted.value = false
      await accountRuntime.refresh(controller.signal).catch(() => {})
      noticeMessage.value = `已导入 ${result.imported.tracks} 首曲目、${result.imported.playlists} 个歌单、${result.imported.history} 条播放历史。`
      options.onSessionChanged?.()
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
      if (generation === currentGen) importing.value = false
    }
  }

  return {
    serverUrl: readonly(serverUrl),
    allowServerUrlEdit: options.allowServerUrlEdit ?? true,
    runtimeMode: readonly(runtimeMode),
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
    accountRuntime,
    getApiClient: () => activeClient,
    getActiveStorage: () => activeStorage,
    getActivePlaylistCovers: () => activePlaylistCovers,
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
      token = undefined
    },
  }
}
