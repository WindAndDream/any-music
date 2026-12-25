import { AppError, MusicSourceError, type CancellationSignal } from '@any-music/core'
import type { MusicSourcePlugin, RemoteResolvedMediaSource, Track } from '@any-music/core'

import type { WebApiClient } from '../../api/client'
import {
  listServerSources,
  resolveServerSourceMedia,
  searchServerSource,
  type ServerReadOnlySourceDescriptor,
  type ServerSourceResolveRequest,
  type ServerSourceResolveResponse,
  type ServerSourceSearchRequest,
  type ServerSourceSearchResponse,
} from '../../api/sources'

/**
 * Bounded, read-only server source gateway port.
 *
 * Future public/licensed server sources plug into this port without requiring
 * browser-side credentials, anti-bot scripts, or external plugin sandboxes.
 */
export interface ServerSourceGatewayPort {
  listSources(signal?: AbortSignal): Promise<readonly ServerReadOnlySourceDescriptor[]>
  search(
    sourceId: string,
    request: ServerSourceSearchRequest,
    signal?: AbortSignal,
  ): Promise<ServerSourceSearchResponse>
  resolveMedia(
    sourceId: string,
    request: ServerSourceResolveRequest,
    signal?: AbortSignal,
  ): Promise<ServerSourceResolveResponse>
}

export function createHttpServerSourceGatewayPort(client: WebApiClient): ServerSourceGatewayPort {
  return {
    listSources: (signal) => listServerSources(client, signal),
    search: (sourceId, request, signal) => searchServerSource(client, sourceId, request, signal),
    resolveMedia: (sourceId, request, signal) =>
      resolveServerSourceMedia(client, sourceId, request, signal),
  }
}

function bindCancellation(cancellation?: CancellationSignal): {
  signal: AbortSignal
  cleanup: () => void
} {
  const controller = new AbortController()
  const cancel = () => controller.abort(new AppError('operation-cancelled'))
  const unsubscribe = cancellation?.subscribe(cancel)
  if (cancellation?.isCancelled()) cancel()
  return {
    signal: controller.signal,
    cleanup: () => unsubscribe?.(),
  }
}

function rejectImport(): never {
  throw new MusicSourceError('unsupported-url', '受控只读服务端音乐源不支持链接导入。')
}

/**
 * Adapts a server-declared read-only source descriptor and gateway port into
 * the standard `MusicSourcePlugin` contract consumed by Classic workbench.
 */
export function createServerReadOnlySourcePlugin(
  descriptor: ServerReadOnlySourceDescriptor,
  gateway: ServerSourceGatewayPort,
): MusicSourcePlugin {
  return {
    descriptor: {
      id: descriptor.id,
      name: descriptor.name,
      description: descriptor.description,
      provenance: 'built-in',
      capabilities: {
        search: descriptor.capabilities.search,
        importUrl: false,
        session: false,
      },
      importUrlScopes: [],
    },
    async checkAvailability() {
      return { status: 'available', checkedAtMs: Date.now() }
    },
    async getSession() {
      return { status: 'not-required' }
    },
    getLoginUrl: () => undefined,
    validateImportUrl: rejectImport,
    importFromUrl: rejectImport,
    search({ query, pageSize }) {
      const normalizedQuery = query.trim()
      const boundedPageSize = Math.max(
        1,
        Math.min(pageSize ?? descriptor.budget.maxPageSize, descriptor.budget.maxPageSize),
      )
      return {
        id: `${descriptor.id}:search:${normalizedQuery.toLowerCase()}`,
        title: normalizedQuery || descriptor.name,
        async *pages({ startPage = 1, cancellation } = {}) {
          if (!descriptor.capabilities.search) {
            throw new MusicSourceError('unsupported-url', '该服务端音乐源不支持搜索。')
          }
          if (!normalizedQuery) return
          const maxAllowedPage = descriptor.budget.maxPageNumber
          for (let page = Math.max(1, startPage); page <= maxAllowedPage; page += 1) {
            if (cancellation?.isCancelled()) throw new AppError('operation-cancelled')
            const { signal, cleanup } = bindCancellation(cancellation)
            let result: ServerSourceSearchResponse
            try {
              // eslint-disable-next-line no-await-in-loop -- lazy sequential pagination
              result = await gateway.search(
                descriptor.id,
                { query: normalizedQuery, page, pageSize: boundedPageSize },
                signal,
              )
            } finally {
              cleanup()
            }
            if (cancellation?.isCancelled()) throw new AppError('operation-cancelled')
            yield {
              items: result.items,
              pageNumber: result.pageNumber,
              pageSize: result.pageSize,
              total: result.total,
              hasMore: result.hasMore && page < descriptor.budget.maxPageNumber,
            }
            if (!result.hasMore) break
          }
        },
      }
    },
    async resolveMedia(requested: Track, options): Promise<RemoteResolvedMediaSource> {
      if (options?.cancellation?.isCancelled()) throw new AppError('operation-cancelled')
      if (!descriptor.capabilities.resolveMedia) {
        throw new MusicSourceError('unsupported-url', '该服务端音乐源不支持媒体解析。')
      }
      if (requested.source.pluginId !== descriptor.id) {
        throw new MusicSourceError('not-found', '曲目不属于当前服务端音乐源。')
      }
      const { signal, cleanup } = bindCancellation(options?.cancellation)
      try {
        const { media } = await gateway.resolveMedia(
          descriptor.id,
          {
            resourceId: requested.source.resourceId,
            ...(options?.qualityId ? { qualityId: options.qualityId } : {}),
          },
          signal,
        )
        if (options?.cancellation?.isCancelled()) throw new AppError('operation-cancelled')
        return {
          type: 'remote-url',
          url: media.url,
          backupUrls: media.backupUrls,
          quality: media.quality,
          availableQualities: media.availableQualities,
          mimeType: media.mimeType,
          durationMs: media.durationMs,
          loadingStrategy: media.loadingStrategy,
        }
      } finally {
        cleanup()
      }
    },
  }
}
