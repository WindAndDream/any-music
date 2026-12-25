import { AppError, PLAYLIST_COVER_MAX_LENGTH } from '@any-music/core'
import type { createPlaylistCoverCache } from '@any-music/music-workbench/storage'

import type { ServiceApiClient } from '../api/client'
import {
  deleteCover,
  getCoverBytes,
  isCoverMimeType,
  retainCovers,
  SERVER_COVER_MAX_BYTES,
  uploadCover,
  type CoverMimeType,
} from '../api/covers'

export type PlaylistCoverCache = ReturnType<typeof createPlaylistCoverCache>

const COVER_ID_PATTERN = /^playlist-cover:[a-f0-9-]{36}$/
const DATA_URL_PATTERN = /^data:(image\/(?:jpeg|png|webp));base64,([A-Za-z0-9+/]+={0,2})$/

function decodeBase64(base64: string): Uint8Array {
  const binary = atob(base64)
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i)
  }
  return bytes
}

function encodeBase64(bytes: Uint8Array): string {
  let binary = ''
  const chunkSize = 0x8000
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize))
  }
  return btoa(binary)
}

function parseCoverDataUrl(dataUrl: string): { mimeType: CoverMimeType; bytes: Uint8Array } {
  if (typeof dataUrl !== 'string' || dataUrl.length > PLAYLIST_COVER_MAX_LENGTH) {
    throw new AppError('invalid-input', '封面格式无效或图片过大。')
  }
  const match = DATA_URL_PATTERN.exec(dataUrl)
  if (!match) {
    throw new AppError('invalid-input', '封面格式无效或图片过大。')
  }
  const [, mimeType, payload] = match
  if (!mimeType || !payload || !isCoverMimeType(mimeType)) {
    throw new AppError('invalid-input', '封面格式无效或图片过大。')
  }
  let bytes: Uint8Array
  try {
    bytes = decodeBase64(payload)
  } catch (cause) {
    throw new AppError('invalid-input', '封面格式无效或图片过大。', { cause })
  }
  if (bytes.byteLength === 0 || bytes.byteLength > SERVER_COVER_MAX_BYTES) {
    throw new AppError('invalid-input', '封面格式无效或图片过大。')
  }
  return { mimeType, bytes }
}

function createDisplayUrl(
  bytes: Uint8Array,
  mimeType: CoverMimeType,
): { url: string; revocable: boolean } {
  if (typeof URL.createObjectURL === 'function') {
    const copy = new Uint8Array(bytes.byteLength)
    copy.set(bytes)
    const blob = new Blob([copy.buffer], { type: mimeType })
    return { url: URL.createObjectURL(blob), revocable: true }
  }
  return { url: `data:${mimeType};base64,${encodeBase64(bytes)}`, revocable: false }
}

function revokeDisplayUrl(entry: { url: string; revocable: boolean } | undefined): void {
  if (entry?.revocable && typeof URL.revokeObjectURL === 'function') {
    URL.revokeObjectURL(entry.url)
  }
}

export function createServerPlaylistCoverCache(client: ServiceApiClient): PlaylistCoverCache {
  const cachedUrls = new Map<string, { url: string; revocable: boolean }>()
  const pendingReads = new Map<string, Promise<string | undefined>>()
  const activeControllers = new Set<AbortController>()
  let disposed = false

  function startController(): AbortController {
    const controller = new AbortController()
    activeControllers.add(controller)
    return controller
  }

  function finishController(controller: AbortController): void {
    activeControllers.delete(controller)
  }

  return {
    async read(id: string): Promise<string | undefined> {
      if (disposed || !COVER_ID_PATTERN.test(id)) return undefined
      const cached = cachedUrls.get(id)
      if (cached) return cached.url

      const inflight = pendingReads.get(id)
      if (inflight) return inflight

      const controller = startController()
      let promise: Promise<string | undefined> | undefined
      promise = (async () => {
        try {
          const payload = await getCoverBytes(client, id, controller.signal)
          if (disposed || !payload) return undefined
          const display = createDisplayUrl(payload.bytes, payload.mimeType)
          revokeDisplayUrl(cachedUrls.get(id))
          cachedUrls.set(id, display)
          return display.url
        } finally {
          finishController(controller)
          if (pendingReads.get(id) === promise) pendingReads.delete(id)
        }
      })()
      pendingReads.set(id, promise)
      return promise
    },

    async put(dataUrl: string): Promise<string> {
      if (disposed) {
        throw new AppError('storage-write-failed', '封面存储已关闭。')
      }
      const { mimeType, bytes } = parseCoverDataUrl(dataUrl)
      const controller = startController()
      try {
        const meta = await uploadCover(client, bytes, mimeType, controller.signal)
        if (disposed) {
          throw new AppError('operation-cancelled', '封面存储已关闭。')
        }
        const display = createDisplayUrl(bytes, meta.mimeType)
        revokeDisplayUrl(cachedUrls.get(meta.coverId))
        cachedUrls.set(meta.coverId, display)
        return meta.coverId
      } finally {
        finishController(controller)
      }
    },

    async retain(ids: readonly string[]): Promise<void> {
      if (disposed) return
      const validIds = ids.filter((id) => COVER_ID_PATTERN.test(id))
      const keep = new Set(validIds)
      for (const [id, entry] of cachedUrls) {
        if (!keep.has(id)) {
          revokeDisplayUrl(entry)
          cachedUrls.delete(id)
        }
      }
      const controller = startController()
      try {
        await retainCovers(client, validIds, controller.signal)
      } finally {
        finishController(controller)
      }
    },

    async remove(id: string): Promise<void> {
      if (disposed || !COVER_ID_PATTERN.test(id)) return
      revokeDisplayUrl(cachedUrls.get(id))
      cachedUrls.delete(id)
      const controller = startController()
      try {
        await deleteCover(client, id, controller.signal)
      } finally {
        finishController(controller)
      }
    },

    async dispose(): Promise<void> {
      if (disposed) return
      disposed = true
      for (const controller of activeControllers) controller.abort()
      activeControllers.clear()
      pendingReads.clear()
      for (const entry of cachedUrls.values()) revokeDisplayUrl(entry)
      cachedUrls.clear()
    },
  }
}
