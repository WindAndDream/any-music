import { AppError, createAppErrorState } from '@any-music/core'
import type { CancellationSignal, HttpClient, MusicSourceSession, Track } from '@any-music/core'
import type { SourceInvalidation } from '@any-music/music-workbench'
import { readonly, shallowRef, toRaw } from 'vue'
import type { Ref } from 'vue'

import {
  cancelBackendQrLogin,
  checkBackendAccount,
  createBackendAccount,
  createBackendMediaGrant,
  deleteBackendAccount,
  deleteBackendMediaGrant,
  listBackendAccounts,
  pollBackendQrLogin,
  proxyBackendAccountHttp,
  startBackendQrLogin,
  updateBackendAccount,
  type BackendAccountPlatformId,
  type BackendSourceAccount,
  type MediaGrantResponse,
  type QrPollResponse,
  type QrStartResponse,
} from '../api/accounts'
import type { ServiceApiClient } from '../api/client'

export interface BackendAccountSelectionStorage {
  read(): Readonly<Record<string, string>>
  write(value: Readonly<Record<string, string>>): void
}

function createDefaultSelectionStorage(storageKey: string): BackendAccountSelectionStorage {
  const memory: Record<string, string> = {}
  return {
    read() {
      try {
        if (typeof localStorage !== 'undefined') {
          const raw = JSON.parse(localStorage.getItem(storageKey) ?? '{}') as unknown
          if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
            return Object.fromEntries(
              Object.entries(raw).filter(
                (entry): entry is [string, string] => typeof entry[1] === 'string',
              ),
            )
          }
        }
      } catch {
        /* ignore malformed selection preference */
      }
      return { ...memory }
    },
    write(value) {
      Object.assign(memory, value)
      try {
        if (typeof localStorage !== 'undefined') {
          localStorage.setItem(storageKey, JSON.stringify(value))
        }
      } catch {
        /* ignore quota errors for ephemeral selection preference */
      }
    },
  }
}

function decodeBase64Bytes(base64: string): Uint8Array {
  const binary = atob(base64)
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i)
  }
  return bytes
}

export class BackendAccountRuntime {
  private readonly getClient: () => ServiceApiClient | undefined
  private readonly selectionStorage: BackendAccountSelectionStorage
  private readonly invalidationListeners = new Set<(event: SourceInvalidation) => void>()
  private readonly trackAccounts = new WeakMap<Track, string>()
  private readonly accountsRef = shallowRef<readonly BackendSourceAccount[]>([])
  private readonly selectedAccountIdsRef = shallowRef<Readonly<Record<string, string>>>({})
  private readonly sessionUserNamesRef = shallowRef<ReadonlyMap<string, string>>(new Map())

  readonly accounts: Readonly<Ref<readonly BackendSourceAccount[]>> = readonly(this.accountsRef)
  readonly selectedAccountIds: Readonly<Ref<Readonly<Record<string, string>>>> = readonly(
    this.selectedAccountIdsRef,
  )
  readonly sessionUserNames: Readonly<Ref<ReadonlyMap<string, string>>> = readonly(
    this.sessionUserNamesRef,
  )

  constructor(options: {
    getClient: () => ServiceApiClient | undefined
    selectionStorageKey?: string
    selectionStorage?: BackendAccountSelectionStorage
  }) {
    this.getClient = options.getClient
    this.selectionStorage =
      options.selectionStorage ??
      createDefaultSelectionStorage(
        options.selectionStorageKey ?? 'any-music:backend:selected-accounts:v1',
      )
    this.selectedAccountIdsRef.value = this.selectionStorage.read()
  }

  private requireClient(): ServiceApiClient {
    const client = this.getClient()
    if (!client) {
      throw new AppError('network-error', '请先连接 Any Music 后端服务。')
    }
    return client
  }

  subscribeSourceInvalidation = (listener: (event: SourceInvalidation) => void): (() => void) => {
    this.invalidationListeners.add(listener)
    return () => this.invalidationListeners.delete(listener)
  }

  rememberSessionUserName(accountId: string, session: MusicSourceSession): void {
    const name = session.status === 'signed-in' ? session.user.name.trim() : ''
    if (!name && session.status !== 'signed-out' && session.status !== 'expired') return
    const next = new Map(this.sessionUserNamesRef.value)
    if (name) next.set(accountId, name)
    else next.delete(accountId)
    this.sessionUserNamesRef.value = next
  }

  rememberTrackAccount(track: Track, accountId: string): void {
    this.trackAccounts.set(toRaw(track), accountId)
    const account = this.accountsRef.value.find((item) => item.id === accountId)
    if (account) {
      track.acquisition = { accountId, accountName: account.name, acquiredAtMs: Date.now() }
    }
  }

  getTrackAccountId(track: Track): string | undefined {
    return this.trackAccounts.get(toRaw(track))
  }

  getTrackAccountName = (track: Track): string | undefined => {
    const acquisition = track.acquisition
    if (!acquisition) return undefined
    return (
      this.accountsRef.value.find((item) => item.id === acquisition.accountId)?.name ??
      acquisition.accountName
    )
  }

  clear(): void {
    const previous = this.accountsRef.value
    this.accountsRef.value = []
    this.sessionUserNamesRef.value = new Map()
    for (const account of previous) {
      this.emitInvalidation(account, '服务端连接已断开，旧请求已中止。')
    }
  }

  private emitInvalidation(account: BackendSourceAccount, message: string): void {
    const event: SourceInvalidation = {
      pluginId: account.platformId,
      accountId: account.id,
      reason: 'configuration-updated',
      error: createAppErrorState('operation-cancelled', message),
    }
    for (const listener of this.invalidationListeners) listener(event)
  }

  async refresh(signal?: AbortSignal): Promise<readonly BackendSourceAccount[]> {
    const client = this.getClient()
    if (!client) {
      this.clear()
      return []
    }
    const previous = this.accountsRef.value
    const next = await listBackendAccounts(client, signal)
    const nextById = new Map(next.map((item) => [item.id, item]))
    this.accountsRef.value = next
    for (const old of previous) {
      const updated = nextById.get(old.id)
      if (!updated || (old.enabled && !updated.enabled)) {
        this.emitInvalidation(
          old,
          !updated
            ? '列表使用的账号已删除，旧请求已中止。'
            : '列表使用的账号已停用，旧请求已中止。',
        )
      }
    }
    const names = new Map(this.sessionUserNamesRef.value)
    for (const account of next) {
      if (account.platformNickname) names.set(account.id, account.platformNickname)
    }
    for (const id of names.keys()) {
      if (!nextById.has(id)) names.delete(id)
    }
    this.sessionUserNamesRef.value = names
    this.reconcileSelectedAccounts()
    return next
  }

  private reconcileSelectedAccounts(): void {
    const platforms = new Set(this.accountsRef.value.map((account) => account.platformId))
    const nextSelected: Record<string, string> = {}
    for (const platform of platforms) {
      const account = this.getDefaultAccount(platform)
      if (account) nextSelected[platform] = account.id
    }
    if (JSON.stringify(nextSelected) === JSON.stringify(this.selectedAccountIdsRef.value)) return
    this.selectedAccountIdsRef.value = nextSelected
    this.selectionStorage.write(nextSelected)
  }

  getDefaultAccount(platform: BackendAccountPlatformId): BackendSourceAccount | undefined {
    const candidates = this.accountsRef.value.filter(
      (account) => account.platformId === platform && account.enabled && !account.pending,
    )
    const savedId = this.selectedAccountIdsRef.value[platform]
    return (
      candidates.find((account) => account.id === savedId) ??
      candidates.find(
        (account) => account.status === 'ready' && account.state.login === 'signed-in',
      ) ??
      candidates[0]
    )
  }

  getSelectedAccountName(platform: BackendAccountPlatformId): string | undefined {
    const selected = this.getDefaultAccount(platform)
    return selected?.name
  }

  selectAccount(platform: BackendAccountPlatformId, accountId: string): void {
    const match = this.accountsRef.value.find(
      (account) =>
        account.id === accountId &&
        account.platformId === platform &&
        account.enabled &&
        !account.pending,
    )
    if (!match) {
      throw new AppError('invalid-input', '所选账号不可用，请刷新账号列表后重试。')
    }
    const next = { ...this.selectedAccountIdsRef.value, [platform]: accountId }
    this.selectedAccountIdsRef.value = next
    this.selectionStorage.write(next)
  }

  async createAccount(input: {
    platformId: BackendAccountPlatformId
    name: string
    pending?: boolean
  }): Promise<BackendSourceAccount> {
    const created = await createBackendAccount(this.requireClient(), input)
    await this.refresh()
    return created
  }

  async updateAccount(
    accountId: string,
    input: { name?: string; enabled?: boolean },
  ): Promise<BackendSourceAccount> {
    const updated = await updateBackendAccount(this.requireClient(), accountId, input)
    await this.refresh()
    return updated
  }

  async deleteAccount(accountId: string): Promise<void> {
    await deleteBackendAccount(this.requireClient(), accountId)
    await this.refresh()
  }

  async checkAccount(accountId: string): Promise<BackendSourceAccount> {
    const checked = await checkBackendAccount(this.requireClient(), accountId)
    await this.refresh()
    return checked
  }

  async startQrLogin(accountId: string, loginId: string): Promise<QrStartResponse> {
    return startBackendQrLogin(this.requireClient(), accountId, loginId)
  }

  async pollQrLogin(accountId: string, loginId: string): Promise<QrPollResponse> {
    const result = await pollBackendQrLogin(this.requireClient(), accountId, loginId)
    if (result.status === 'signed-in') {
      await this.refresh()
    }
    return result
  }

  async cancelQrLogin(accountId: string, loginId: string): Promise<void> {
    const client = this.getClient()
    if (!client) return
    await cancelBackendQrLogin(client, accountId, loginId).catch(() => {})
  }

  createAccountHttpClient(
    accountId: string,
    operationCancellation?: CancellationSignal,
  ): HttpClient {
    return {
      request: async (input) => {
        const client = this.requireClient()
        const controller = new AbortController()
        const cancel = () => controller.abort(new AppError('operation-cancelled'))
        const unsubA = input.cancellation?.subscribe(cancel)
        const unsubB = operationCancellation?.subscribe(cancel)
        if (input.cancellation?.isCancelled() || operationCancellation?.isCancelled()) {
          cancel()
        }
        try {
          controller.signal.throwIfAborted()
          const wire = await proxyBackendAccountHttp(
            client,
            accountId,
            {
              url: input.url,
              method: input.method,
              headers: input.headers,
              body: typeof input.body === 'string' ? input.body : undefined,
              responseType: input.responseType === 'bytes' ? 'bytes' : 'text',
              timeoutMs: input.timeoutMs,
              maxResponseBytes: input.maxResponseBytes,
            },
            controller.signal,
          )
          return {
            status: wire.status,
            statusText: wire.statusText,
            headers: wire.headers,
            body: wire.isBinary ? decodeBase64Bytes(wire.body) : wire.body,
          }
        } finally {
          unsubA?.()
          unsubB?.()
        }
      },
    }
  }

  async registerMediaGrant(
    accountId: string,
    url: string,
    headers?: Record<string, string>,
    cancellation?: CancellationSignal,
  ): Promise<MediaGrantResponse> {
    const client = this.requireClient()
    const controller = new AbortController()
    const cancel = () => controller.abort(new AppError('operation-cancelled'))
    const unsubscribe = cancellation?.subscribe(cancel)
    if (cancellation?.isCancelled()) cancel()
    try {
      controller.signal.throwIfAborted()
      return await createBackendMediaGrant(client, { accountId, url, headers }, controller.signal)
    } finally {
      unsubscribe?.()
    }
  }

  async releaseMediaGrant(grantId: string): Promise<void> {
    const client = this.getClient()
    if (!client) return
    await deleteBackendMediaGrant(client, grantId).catch(() => {})
  }
}
