import { AppError } from '@any-music/core'

import type { ServiceApiClient } from './client'

export type CoverMimeType = 'image/jpeg' | 'image/png' | 'image/webp'

export const SERVER_COVER_MAX_BYTES = 512 * 1024

export interface ServerCoverMetadata {
  coverId: string
  mimeType: CoverMimeType
  sizeBytes: number
  sha256: string
  createdAtMs: number
}

export interface ServerCoverPayload {
  bytes: Uint8Array
  mimeType: CoverMimeType
  etag?: string
}

const ALLOWED_COVER_MIMES = new Set<string>(['image/jpeg', 'image/png', 'image/webp'])

export function isCoverMimeType(value: string): value is CoverMimeType {
  return ALLOWED_COVER_MIMES.has(value)
}

export async function uploadCover(
  client: ServiceApiClient,
  bytes: Uint8Array,
  mimeType: CoverMimeType,
  signal?: AbortSignal,
): Promise<ServerCoverMetadata> {
  if (bytes.byteLength === 0 || bytes.byteLength > SERVER_COVER_MAX_BYTES) {
    throw new AppError('invalid-input', '封面格式无效或图片过大。')
  }
  const response = await client.uploadBinary<{ cover: ServerCoverMetadata }>('api/v1/covers', {
    method: 'POST',
    body: bytes,
    contentType: mimeType,
    signal,
  })
  return response.data.cover
}

export async function getCoverBytes(
  client: ServiceApiClient,
  coverId: string,
  signal?: AbortSignal,
): Promise<ServerCoverPayload | undefined> {
  try {
    const response = await client.requestBinary(`api/v1/covers/${encodeURIComponent(coverId)}`, {
      maxBytes: SERVER_COVER_MAX_BYTES,
      signal,
    })
    if (!isCoverMimeType(response.contentType)) {
      throw new AppError('invalid-response', '服务端返回的封面格式不受支持。')
    }
    return {
      bytes: response.bytes,
      mimeType: response.contentType,
      etag: response.etag,
    }
  } catch (cause) {
    if (cause instanceof AppError && cause.code === 'not-found') {
      return undefined
    }
    throw cause
  }
}

export async function deleteCover(
  client: ServiceApiClient,
  coverId: string,
  signal?: AbortSignal,
): Promise<void> {
  try {
    await client.request<{ deletedCoverId: string }>(
      `api/v1/covers/${encodeURIComponent(coverId)}`,
      {
        method: 'DELETE',
        signal,
      },
    )
  } catch (cause) {
    if (cause instanceof AppError && cause.code === 'not-found') {
      return
    }
    throw cause
  }
}

export async function retainCovers(
  client: ServiceApiClient,
  coverIds: readonly string[],
  signal?: AbortSignal,
): Promise<number> {
  const response = await client.request<{ removedCount: number }>('api/v1/covers/retain', {
    method: 'POST',
    body: { coverIds: [...coverIds] },
    signal,
  })
  return response.data.removedCount
}
