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

export type BackendEndpointMode = 'managed-local' | 'custom'

export type BackendStartupFailureReason =
  | 'local-backend-stopped'
  | 'unreachable'
  | 'auth-expired'
  | 'invalid-endpoint'
  | 'timeout'

export interface BackendStartupAlert {
  reason: BackendStartupFailureReason
  targetUrl: string
  endpointMode: BackendEndpointMode
  title: string
  message: string
  error: AppErrorState
}

export interface BackendConnectionConfig {
  serverUrl: string
  mode?: BackendEndpointMode
  token?: string
  rememberToken?: boolean
}

export interface BackendConnectOptions {
  serverUrl?: string
  token?: string
  mode?: BackendEndpointMode
  rememberToken?: boolean
}

export interface BackendConfigStorage {
  read(): BackendConnectionConfig | undefined
  write(config: BackendConnectionConfig): void
}

export interface BackendSessionStoreOptions {
  defaultServerUrl: string
  defaultEndpointMode?: BackendEndpointMode
  allowServerUrlEdit?: boolean
  persistToken?: boolean
  allowRememberTokenToggle?: boolean
  autoDiscoverLocalPort?: boolean
  localPortFallbackSpan?: number
  transport?: ServiceTransport
  configStorage?: BackendConfigStorage
  selectionStorageKey?: string
  readImportableLocalLibrary?: () => unknown
  onSessionChanged?: () => void
}

export function isBackendEndpointMode(value: unknown): value is BackendEndpointMode {
  return value === 'managed-local' || value === 'custom'
}

export function parseBackendConnectionConfig(
  raw: unknown,
  options: { requireRememberTokenForToken?: boolean } = {},
): BackendConnectionConfig | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return undefined
  const record = raw as {
    serverUrl?: unknown
    mode?: unknown
    token?: unknown
    rememberToken?: unknown
  }
  if (typeof record.serverUrl !== 'string' || !record.serverUrl.trim()) return undefined

  const mode = isBackendEndpointMode(record.mode) ? record.mode : undefined
  const rememberToken = typeof record.rememberToken === 'boolean' ? record.rememberToken : undefined
  const rawToken =
    typeof record.token === 'string' && record.token.trim() ? record.token.trim() : undefined
  const token =
    options.requireRememberTokenForToken && rememberToken !== true ? undefined : rawToken

  return {
    serverUrl: record.serverUrl.trim(),
    ...(mode ? { mode } : {}),
    ...(rememberToken !== undefined ? { rememberToken } : {}),
    ...(token ? { token } : {}),
  }
}

function isLoopbackUrl(rawUrl: string): boolean {
  try {
    const parsed = new URL(rawUrl)
    return (
      parsed.hostname === '127.0.0.1' ||
      parsed.hostname === 'localhost' ||
      parsed.hostname === '[::1]' ||
      parsed.hostname === '::1'
    )
  } catch {
    return false
  }
}

function urlsShareOrigin(left: string, right: string): boolean {
  try {
    return new URL(left).origin === new URL(right).origin
  } catch {
    return false
  }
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

function inferBackendEndpointMode(rawUrl: string, portSpan: number): BackendEndpointMode {
  return parseLoopbackDefaultPortUrl(rawUrl, portSpan) ? 'managed-local' : 'custom'
}

export function classifyBackendConnectionFailure(input: {
  error: AppErrorState
  targetUrl: string
  endpointMode: BackendEndpointMode
  stage: 'validate' | 'health' | 'auth' | 'hydrate'
  missingToken?: boolean
}): BackendStartupAlert {
  const targetUrl = input.targetUrl.trim()
  const { error, endpointMode, stage } = input

  if (stage === 'validate' || error.code === 'invalid-input' || error.code === 'unsupported-url') {
    return {
      reason: 'invalid-endpoint',
      targetUrl,
      endpointMode,
      title: '后端地址无效',
      message: targetUrl
        ? `后端地址 ${targetUrl} 格式无效，请填写完整的 http:// 或 https:// 接口地址。`
        : '后端服务地址为空，请前往服务端设置填写有效地址。',
      error,
    }
  }

  if (error.code === 'request-timeout') {
    return {
      reason: 'timeout',
      targetUrl,
      endpointMode,
      title: '连接后端服务超时',
      message: `连接后端 ${targetUrl} 超时，请检查网络或服务响应后重试。`,
      error,
    }
  }

  if (
    error.code === 'not-authenticated' ||
    (stage === 'hydrate' && error.code === 'access-denied')
  ) {
    if (input.missingToken) {
      return {
        reason: 'auth-expired',
        targetUrl,
        endpointMode,
        title: '需要访问令牌',
        message: `云端后端 ${targetUrl} 需要访问令牌（Bearer Token），请前往服务端设置填写。`,
        error,
      }
    }
    return {
      reason: 'auth-expired',
      targetUrl,
      endpointMode,
      title: '访问令牌已失效（401）',
      message: `后端 ${targetUrl} 拒绝了当前访问令牌（401），请前往服务端设置更新令牌。`,
      error,
    }
  }

  if (error.code === 'invalid-response' || error.code === 'not-found') {
    return {
      reason: 'invalid-endpoint',
      targetUrl,
      endpointMode,
      title: '非有效 Any Music 后端接口',
      message: `地址 ${targetUrl} 未返回有效的 Any Music 服务响应，请检查接口地址是否正确。`,
      error,
    }
  }

  if (endpointMode === 'managed-local' || isLoopbackUrl(targetUrl)) {
    return {
      reason: 'local-backend-stopped',
      targetUrl,
      endpointMode,
      title: '本机后端服务未启动',
      message: `无法连接本机后端 ${targetUrl}，请确认本地后端服务已启动后重试。`,
      error,
    }
  }

  return {
    reason: 'unreachable',
    targetUrl,
    endpointMode,
    title: '后端接口不可达',
    message: `无法连接后端接口 ${targetUrl}，请检查网络、服务状态或地址配置。`,
    error,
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
  readonly endpointMode: Readonly<Ref<BackendEndpointMode>>
  readonly allowServerUrlEdit: boolean
  readonly allowRememberTokenToggle: boolean
  readonly rememberToken: Readonly<Ref<boolean>>
  readonly hasSavedToken: Readonly<Ref<boolean>>
  readonly runtimeMode: Readonly<Ref<ServerRuntimeMode | undefined>>
  readonly status: Readonly<Ref<BackendConnectionStatus>>
  readonly isConnected: ComputedRef<boolean>
  readonly busy: ComputedRef<boolean>
  readonly importing: Readonly<Ref<boolean>>
  readonly pendingWrites: Readonly<Ref<number>>
  readonly syncErrorState: Readonly<Ref<AppErrorState | undefined>>
  readonly syncErrorMessage: ComputedRef<string>
  readonly startupAlert: Readonly<Ref<BackendStartupAlert | undefined>>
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
  connect(options?: BackendConnectOptions): Promise<boolean>
  setRememberToken(remember: boolean): void
  disconnect(): void
  reloadFromServer(): Promise<boolean>
  importLocalLibrary(): Promise<LibraryImportCounts | undefined>
  refreshLocalImportInspection(): void
  dismissSyncError(): void
  dismissStartupAlert(): void
  dismissNotice(): void
  flushPendingWrites(): Promise<void>
  dispose(): void
}

export function createBackendSessionStore(
  options: BackendSessionStoreOptions,
): BackendSessionStore {
  const transport = options.transport ?? createFetchTransport()
  const portSpan = Math.max(1, options.localPortFallbackSpan ?? DEFAULT_LOCAL_BACKEND_PORT_SPAN)
  const allowRememberTokenToggle = options.allowRememberTokenToggle ?? false
  const savedConfig = options.configStorage?.read()
  const initialServerUrl = savedConfig?.serverUrl?.trim() || options.defaultServerUrl
  const initialEndpointMode: BackendEndpointMode = savedConfig
    ? (savedConfig.mode ?? inferBackendEndpointMode(initialServerUrl, portSpan))
    : (options.defaultEndpointMode ?? inferBackendEndpointMode(initialServerUrl, portSpan))
  const initialRememberToken = allowRememberTokenToggle
    ? (savedConfig?.rememberToken ?? Boolean(savedConfig?.token))
    : Boolean(options.persistToken)

  const serverUrl = shallowRef(initialServerUrl)
  const endpointMode = shallowRef<BackendEndpointMode>(initialEndpointMode)
  const rememberToken = shallowRef(initialRememberToken)
  const runtimeMode = shallowRef<ServerRuntimeMode | undefined>(undefined)
  const status = shallowRef<BackendConnectionStatus>('disconnected')
  const importing = shallowRef(false)
  const pendingWrites = shallowRef(0)
  const syncErrorState = shallowRef<AppErrorState | undefined>(undefined)
  const startupAlert = shallowRef<BackendStartupAlert | undefined>(undefined)
  const isConflicted = shallowRef(false)
  const noticeMessage = shallowRef('')
  const libraryRevision = shallowRef<number | undefined>(undefined)
  const profileDisplayName = shallowRef<string | undefined>(undefined)

  function shouldPersistToken(): boolean {
    return allowRememberTokenToggle ? rememberToken.value : Boolean(options.persistToken)
  }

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

  let token: string | undefined = shouldPersistToken()
    ? savedConfig?.token?.trim() || undefined
    : undefined
  const hasSavedToken = shallowRef(Boolean(token))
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

  function writePersistedConfig(
    targetUrl: string,
    mode: BackendEndpointMode,
    candidateToken: string | undefined,
  ): void {
    const savedToken = shouldPersistToken() && candidateToken ? candidateToken : undefined
    hasSavedToken.value = Boolean(savedToken)
    options.configStorage?.write({
      serverUrl: targetUrl,
      mode,
      ...(allowRememberTokenToggle ? { rememberToken: rememberToken.value } : {}),
      ...(savedToken ? { token: savedToken } : {}),
    })
  }

  function setRememberToken(remember: boolean): void {
    if (!allowRememberTokenToggle) return
    rememberToken.value = remember
    writePersistedConfig(serverUrl.value, endpointMode.value, token)
  }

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
    startupAlert.value = authError
      ? classifyBackendConnectionFailure({
          error: authError,
          targetUrl: serverUrl.value,
          endpointMode: endpointMode.value,
          stage: 'hydrate',
        })
      : undefined
    status.value = 'disconnected'
    activeStorage = createEphemeralMemoryStorage()
    options.onSessionChanged?.()
  }

  async function connect(connectOptions: BackendConnectOptions = {}): Promise<boolean> {
    const previousUrl = serverUrl.value
    const targetUrl = (connectOptions.serverUrl ?? previousUrl).trim()
    const nextMode: BackendEndpointMode =
      connectOptions.mode ??
      (connectOptions.serverUrl !== undefined
        ? inferBackendEndpointMode(targetUrl, portSpan)
        : endpointMode.value)

    if (!targetUrl) {
      const errorState = toAppErrorState(
        new Error('请输入后端服务地址。'),
        'invalid-input',
        '请输入后端服务地址。',
      )
      syncErrorState.value = errorState
      startupAlert.value = classifyBackendConnectionFailure({
        error: errorState,
        targetUrl,
        endpointMode: nextMode,
        stage: 'validate',
      })
      return false
    }
    try {
      const parsed = new URL(targetUrl)
      if (!['http:', 'https:'].includes(parsed.protocol)) {
        throw new Error('后端地址必须为 http:// 或 https://。')
      }
    } catch {
      const errorState = toAppErrorState(
        new Error('后端地址格式无效，请输入完整的 http:// 或 https:// 地址。'),
        'invalid-input',
        '后端地址格式无效，请输入完整的 http:// 或 https:// 地址。',
      )
      syncErrorState.value = errorState
      startupAlert.value = classifyBackendConnectionFailure({
        error: errorState,
        targetUrl,
        endpointMode: nextMode,
        stage: 'validate',
      })
      return false
    }

    const nextRememberToken =
      allowRememberTokenToggle && connectOptions.rememberToken !== undefined
        ? connectOptions.rememberToken
        : rememberToken.value
    const candidateToken =
      connectOptions.token !== undefined
        ? connectOptions.token.trim() || undefined
        : connectOptions.serverUrl === undefined || urlsShareOrigin(targetUrl, previousUrl)
          ? token
          : undefined
    const isExplicitConfig =
      connectOptions.serverUrl !== undefined ||
      connectOptions.mode !== undefined ||
      connectOptions.rememberToken !== undefined ||
      connectOptions.token !== undefined

    generation += 1
    const currentGen = generation
    teardownBridge()
    serverUrl.value = targetUrl
    endpointMode.value = nextMode
    rememberToken.value = nextRememberToken
    token = candidateToken
    if (isExplicitConfig) {
      writePersistedConfig(targetUrl, nextMode, candidateToken)
    }

    isConflicted.value = false
    syncErrorState.value = undefined
    startupAlert.value = undefined
    noticeMessage.value = ''
    status.value = 'connecting'

    const controller = new AbortController()
    activeRequest = controller
    let failureStage: 'health' | 'hydrate' = 'health'
    let resolvedUrl = targetUrl

    try {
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
        const loopback =
          options.autoDiscoverLocalPort &&
          nextMode === 'managed-local' &&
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

      const nextToken = health.mode === 'remote-service' ? candidateToken : undefined
      if (health.mode === 'remote-service' && !nextToken) {
        activeRequest = undefined
        status.value = 'disconnected'
        const errorState = toAppErrorState(
          new Error('云端后端需要访问令牌（Bearer Token）。'),
          'not-authenticated',
          '云端后端需要访问令牌（Bearer Token）。',
        )
        syncErrorState.value = errorState
        startupAlert.value = classifyBackendConnectionFailure({
          error: errorState,
          targetUrl: resolvedUrl,
          endpointMode: nextMode,
          stage: 'auth',
          missingToken: true,
        })
        return false
      }

      const { client, nextBridge } = buildBridgeForGeneration(currentGen, resolvedUrl, nextToken)
      const nextCovers = createServerPlaylistCoverCache(client)

      failureStage = 'hydrate'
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
      startupAlert.value = undefined
      writePersistedConfig(resolvedUrl, nextMode, nextToken)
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
      startupAlert.value = classifyBackendConnectionFailure({
        error: errorState,
        targetUrl: resolvedUrl,
        endpointMode: nextMode,
        stage: failureStage,
      })
      status.value =
        errorState.code === 'not-authenticated' || errorState.code === 'access-denied'
          ? 'disconnected'
          : 'error'
      return false
    }
  }

  async function reloadFromServer(): Promise<boolean> {
    const ok = await connect()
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
    endpointMode: readonly(endpointMode),
    allowServerUrlEdit: options.allowServerUrlEdit ?? true,
    allowRememberTokenToggle,
    rememberToken: readonly(rememberToken),
    hasSavedToken: readonly(hasSavedToken),
    runtimeMode: readonly(runtimeMode),
    status: readonly(status),
    isConnected,
    busy,
    importing: readonly(importing),
    pendingWrites: readonly(pendingWrites),
    syncErrorState: readonly(syncErrorState),
    syncErrorMessage,
    startupAlert: readonly(startupAlert),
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
    setRememberToken,
    disconnect: () => disconnectInternal(),
    reloadFromServer,
    importLocalLibrary,
    refreshLocalImportInspection,
    dismissSyncError() {
      syncErrorState.value = undefined
    },
    dismissStartupAlert() {
      startupAlert.value = undefined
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
      startupAlert.value = undefined
    },
  }
}
