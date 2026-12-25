import { AppError, toAppErrorState } from '@any-music/core'
import type {
  CancellationSignal,
  MediaResolveOptions,
  MusicSourcePlugin,
  Track,
  TrackListing,
  TrackPage,
} from '@any-music/core'
import { CancellationSource } from '@any-music/network-routing'
import type { ModuleDescriptor, ModuleRuntime } from '@any-music/plugin-center'
import {
  BILIBILI_MUSIC_SOURCE_DESCRIPTOR,
  createBilibiliSourceModule,
  parseBilibiliImportUrl,
} from '@any-music/plugin-source-bilibili'
import {
  NETEASE_MUSIC_SOURCE_DESCRIPTOR,
  createNeteaseSourceModule,
  parseNeteaseImportUrl,
} from '@any-music/plugin-source-netease'

import type { BackendAccountPlatformId, BackendSourceAccount } from '../api/accounts'
import type { BackendAccountRuntime } from '../platform/backend-account-runtime'

export const BACKEND_SOURCE_PLATFORMS = [
  {
    id: 'bilibili' as const,
    name: BILIBILI_MUSIC_SOURCE_DESCRIPTOR.name,
    descriptor: BILIBILI_MUSIC_SOURCE_DESCRIPTOR,
    createModule: (runtime: ModuleRuntime): ModuleDescriptor => createBilibiliSourceModule(runtime),
    validateImportUrl: (url: string) => void parseBilibiliImportUrl(url),
    loginUrl: 'https://www.bilibili.com/',
    loadPlugin: async (
      runtime: BackendAccountRuntime,
      accountId: string,
      cancellation?: CancellationSignal,
    ): Promise<MusicSourcePlugin> => {
      const { BilibiliApi, BilibiliMusicSourcePlugin } =
        await import('@any-music/plugin-source-bilibili/runtime')
      const http = runtime.createAccountHttpClient(accountId, cancellation)
      // Backend media grants stream DASH audio directly with Referer & CookieStore.
      return new BilibiliMusicSourcePlugin(new BilibiliApi(http, cancellation), () => true)
    },
  },
  {
    id: 'netease' as const,
    name: NETEASE_MUSIC_SOURCE_DESCRIPTOR.name,
    descriptor: NETEASE_MUSIC_SOURCE_DESCRIPTOR,
    createModule: (runtime: ModuleRuntime): ModuleDescriptor => createNeteaseSourceModule(runtime),
    validateImportUrl: (url: string) => void parseNeteaseImportUrl(url),
    loginUrl: 'https://music.163.com/',
    loadPlugin: async (
      runtime: BackendAccountRuntime,
      accountId: string,
      cancellation?: CancellationSignal,
    ): Promise<MusicSourcePlugin> => {
      const { NeteaseApi, NeteaseMusicSourcePlugin } =
        await import('@any-music/plugin-source-netease/runtime')
      const http = runtime.createAccountHttpClient(accountId, cancellation)
      return new NeteaseMusicSourcePlugin(new NeteaseApi(http, cancellation))
    },
  },
] as const

export function createBackendSourceModules(runtime: ModuleRuntime): readonly ModuleDescriptor[] {
  return BACKEND_SOURCE_PLATFORMS.map((entry) => entry.createModule(runtime))
}

function requireUsableAccount(
  runtime: BackendAccountRuntime,
  platformId: BackendAccountPlatformId,
  preferredAccountId?: string,
): BackendSourceAccount {
  const accounts = runtime.accounts.value.filter(
    (account) => account.platformId === platformId && account.enabled && !account.pending,
  )
  const account =
    (preferredAccountId ? accounts.find((item) => item.id === preferredAccountId) : undefined) ??
    runtime.getDefaultAccount(platformId)
  if (!account) {
    throw new AppError(
      'account-unavailable',
      '该平台暂无可用账号，请先在账号设置中添加并扫码登录。',
    )
  }
  if (account.state.login !== 'signed-in' || account.status !== 'ready') {
    throw new AppError('not-authenticated', '该账号尚未登录或已过期，请重新扫码登录。')
  }
  return account
}

/**
 * Builds standard `MusicSourcePlugin` instances for Bilibili & NetEase backed by
 * the unified Rust backend's encrypted CookieStore HTTP & Range media grants.
 */
export function createBackendMusicSources(
  runtime: BackendAccountRuntime,
  options: { platforms?: readonly BackendAccountPlatformId[] } = {},
): readonly MusicSourcePlugin[] {
  const entries = options.platforms
    ? BACKEND_SOURCE_PLATFORMS.filter((entry) => options.platforms!.includes(entry.id))
    : BACKEND_SOURCE_PLATFORMS

  return entries.map((entry) => {
    function createListing(
      operation: 'search' | 'import',
      request: { query?: string; url?: string; pageSize?: number },
    ): TrackListing {
      if (request.url) entry.validateImportUrl(request.url)
      if (operation === 'search' && !request.query?.trim()) {
        throw new AppError('invalid-input', '搜索关键词不能为空。')
      }
      let boundAccount: BackendSourceAccount | undefined
      const result: TrackListing = {
        id: crypto.randomUUID(),
        title: operation === 'search' ? `搜索：${request.query}` : '导入音乐',
        sourceUrl: request.url,
        get account() {
          if (!boundAccount) return undefined
          const current = runtime.accounts.value.find((item) => item.id === boundAccount?.id)
          return {
            id: boundAccount.id,
            state: current?.state,
            name:
              runtime.sessionUserNames.value.get(boundAccount.id) ??
              current?.platformNickname ??
              boundAccount.platformNickname,
            customName: current?.name ?? boundAccount.name,
          }
        },
        async *pages(pageOptions) {
          const account = requireUsableAccount(runtime, entry.id, boundAccount?.id)
          boundAccount = account
          const signalSource = new CancellationSource()
          const detachCancel = pageOptions?.cancellation?.subscribe(() => signalSource.cancel())
          const detachInvalidation = runtime.subscribeSourceInvalidation((event) => {
            if (event.accountId === account.id) signalSource.cancel()
          })
          if (pageOptions?.cancellation?.isCancelled()) signalSource.cancel()

          let iterator: AsyncIterator<TrackPage> | undefined
          try {
            const plugin = await entry.loadPlugin(runtime, account.id, signalSource.signal)
            const sourceListing =
              operation === 'search'
                ? plugin.search({ query: request.query!, pageSize: request.pageSize })
                : plugin.importFromUrl({ url: request.url!, pageSize: request.pageSize })
            result.title = sourceListing.title
            result.sourceUrl = sourceListing.sourceUrl
            result.estimatedTotal = sourceListing.estimatedTotal

            const pageStream = sourceListing.pages({
              ...pageOptions,
              cancellation: signalSource.signal,
            })
            iterator = pageStream[Symbol.asyncIterator]()

            while (true) {
              if (signalSource.signal.isCancelled()) throw new AppError('operation-cancelled')
              // eslint-disable-next-line no-await-in-loop
              const next = await iterator.next()
              if (next.done) return
              for (const track of next.value.items) {
                runtime.rememberTrackAccount(track, account.id)
              }
              yield next.value
            }
          } finally {
            detachCancel?.()
            detachInvalidation()
            signalSource.cancel()
            await iterator?.return?.()
          }
        },
      }
      return result
    }

    return {
      descriptor: entry.descriptor,
      validateImportUrl: entry.validateImportUrl,
      checkAvailability: async () => ({ status: 'available' as const, checkedAtMs: Date.now() }),
      getLoginUrl: () => entry.loginUrl,
      async getSession() {
        try {
          const account = runtime.getDefaultAccount(entry.id)
          if (!account) return { status: 'signed-out' as const }
          const plugin = await entry.loadPlugin(runtime, account.id)
          const session = await plugin.getSession()
          runtime.rememberSessionUserName(account.id, session)
          if (session.status !== 'signed-in') return session
          return {
            ...session,
            user: {
              ...session.user,
              name: runtime.sessionUserNames.value.get(account.id) ?? session.user.name,
              customName: account.name,
            },
          }
        } catch (error) {
          return {
            status: 'unavailable' as const,
            error: toAppErrorState(error, 'upstream-error', '登录状态检查失败。'),
          }
        }
      },
      search: (request) => createListing('search', request),
      importFromUrl: (request) => createListing('import', request),
      async resolveMedia(track: Track, resolveOptions?: MediaResolveOptions) {
        const account = requireUsableAccount(runtime, entry.id, runtime.getTrackAccountId(track))
        const signalSource = new CancellationSource()
        const detachCancel = resolveOptions?.cancellation?.subscribe(() => signalSource.cancel())
        const detachInvalidation = runtime.subscribeSourceInvalidation((event) => {
          if (event.accountId === account.id) signalSource.cancel()
        })
        if (resolveOptions?.cancellation?.isCancelled()) signalSource.cancel()

        const grantIds: string[] = []
        let resolvedSource: Awaited<ReturnType<MusicSourcePlugin['resolveMedia']>> | undefined
        let released = false
        const cleanup = () => {
          if (released) return
          released = true
          resolvedSource?.release?.()
          for (const grantId of grantIds) {
            void runtime.releaseMediaGrant(grantId)
          }
        }

        try {
          const plugin = await entry.loadPlugin(runtime, account.id, signalSource.signal)
          resolvedSource = await plugin.resolveMedia(track, {
            ...resolveOptions,
            cancellation: signalSource.signal,
          })
          if (resolvedSource.type !== 'remote-url') {
            return { ...resolvedSource, accountId: account.id, release: cleanup }
          }
          const headers = resolvedSource.requestHeaders
            ? { ...resolvedSource.requestHeaders }
            : undefined
          const urls = [resolvedSource.url, ...resolvedSource.backupUrls]
          const registered = await Promise.all(
            urls.map((url) =>
              runtime.registerMediaGrant(account.id, url, headers, signalSource.signal),
            ),
          )
          for (const grant of registered) grantIds.push(grant.grantId)
          if (signalSource.signal.isCancelled()) {
            throw new AppError('operation-cancelled')
          }
          return {
            ...resolvedSource,
            accountId: account.id,
            url: registered[0]!.url,
            backupUrls: registered.slice(1).map((grant) => grant.url),
            requestHeaders: undefined,
            release: cleanup,
          }
        } catch (cause) {
          cleanup()
          throw cause
        } finally {
          detachCancel?.()
          detachInvalidation()
        }
      },
    } satisfies MusicSourcePlugin
  })
}
