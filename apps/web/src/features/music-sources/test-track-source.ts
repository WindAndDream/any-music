import { AppError, MusicSourceError } from '@any-music/core'
import type { MusicSourcePlugin, Track } from '@any-music/core'

const track: Track = {
  id: 'web-test:audio:tone',
  title: '同源测试曲目',
  artists: [{ name: 'Any Music' }],
  durationMs: 2_000,
  source: { pluginId: 'web-test', mediaKind: 'audio', resourceId: 'tone' },
}
const quality = { id: 'pcm', label: 'WAV', rank: 1, bitrate: 256_000 }

function rejectImport(): never {
  throw new MusicSourceError('unsupported-url', '同源测试曲目可以通过搜索找到。')
}

export function createTestTrackSource(mediaUrl: string): MusicSourcePlugin {
  return {
    descriptor: {
      id: track.source.pluginId,
      name: '同源测试',
      description: '搜索「同源测试」即可找到随 Web 版发布的测试曲目。',
      provenance: 'built-in',
      capabilities: { search: true, importUrl: false, session: false },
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
    search({ query }) {
      const search = query.trim().toLowerCase()
      const items = [track.title, ...track.artists.map(({ name }) => name)].some((name) =>
        name.toLowerCase().includes(search),
      )
        ? [track]
        : []
      return {
        id: `web-test:search:${search}`,
        title: query,
        estimatedTotal: items.length,
        async *pages({ startPage = 1, cancellation } = {}) {
          if (cancellation?.isCancelled()) throw new AppError('operation-cancelled')
          if (startPage === 1)
            yield { items, pageNumber: 1, pageSize: 1, total: items.length, hasMore: false }
        },
      }
    },
    async resolveMedia(requested, options) {
      if (options?.cancellation?.isCancelled()) throw new AppError('operation-cancelled')
      if (
        requested.source.pluginId !== track.source.pluginId ||
        requested.source.mediaKind !== track.source.mediaKind ||
        requested.source.resourceId !== track.source.resourceId
      )
        throw new MusicSourceError('not-found', '找不到同源测试曲目。')
      if (options?.qualityId && options.qualityId !== quality.id)
        throw new MusicSourceError('invalid-input', '测试曲目只提供 WAV 音质。')
      return {
        type: 'remote-url',
        url: mediaUrl,
        backupUrls: [],
        quality,
        availableQualities: [quality],
        mimeType: 'audio/wav',
        durationMs: track.durationMs,
        loadingStrategy: 'eager',
      }
    },
  }
}
