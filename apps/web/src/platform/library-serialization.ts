import { LOCAL_MUSIC_LIBRARY_SCHEMA_VERSION } from '@any-music/core'
import type {
  CustomTrackDefinition,
  LibraryTrackRecord,
  LocalMusicLibrarySnapshot,
  MusicPlaylist,
  PlaybackHistoryEntry,
  Track,
} from '@any-music/core'
import {
  inspectLocalMusicLibrary,
  LOCAL_MUSIC_LIBRARY_STORAGE_KEY,
} from '@any-music/music-workbench/storage'

import type {
  ImportHistoryPayload,
  ImportPlaylistPayload,
  LibraryImportPayload,
  ServerCustomTrackAsset,
  ServerLibrarySnapshot,
  UpsertCustomTrackPayload,
  UpsertTrackPayload,
} from '../api/library'
import { webStorage } from './web-storage'

export interface LocalLibraryImportCounts {
  tracks: number
  playlists: number
  history: number
  customTracks: number
}

export type LocalLibraryImportInspection =
  | { status: 'absent' }
  | { status: 'blocked'; reason: string }
  | {
      status: 'ready'
      counts: LocalLibraryImportCounts
      payload: LibraryImportPayload
    }

function toNonNegativeInt(value: number | undefined): number | undefined {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < 0) return undefined
  return Math.round(value)
}

function toPositiveInt(value: number | undefined): number | undefined {
  const rounded = toNonNegativeInt(value)
  return rounded !== undefined && rounded >= 1 ? rounded : undefined
}

export function sanitizeTrackForApi(track: Track): Track {
  const sanitized: Track = {
    id: track.id,
    title: track.title,
    artists: track.artists.map((artist) => ({
      name: artist.name,
      ...(artist.id ? { id: artist.id } : {}),
    })),
    source: {
      pluginId: track.source.pluginId,
      mediaKind: track.source.mediaKind,
      resourceId: track.source.resourceId,
      ...(track.source.partId ? { partId: track.source.partId } : {}),
      ...(track.source.pageUrl ? { pageUrl: track.source.pageUrl } : {}),
    },
  }
  if (track.artworkUrl) sanitized.artworkUrl = track.artworkUrl
  const durationMs = toNonNegativeInt(track.durationMs)
  if (durationMs !== undefined) sanitized.durationMs = durationMs
  const sourceDurationMs = toNonNegativeInt(track.sourceDurationMs)
  if (sourceDurationMs !== undefined) sanitized.sourceDurationMs = sourceDurationMs
  const publishedAtMs = toNonNegativeInt(track.publishedAtMs)
  if (publishedAtMs !== undefined) sanitized.publishedAtMs = publishedAtMs
  if (track.description) sanitized.description = track.description
  if (track.sourceTags && track.sourceTags.length > 0) {
    sanitized.sourceTags = [...track.sourceTags]
  }
  if (track.statistics) {
    const stats: NonNullable<Track['statistics']> = {}
    const playCount = toNonNegativeInt(track.statistics.playCount)
    const danmakuCount = toNonNegativeInt(track.statistics.danmakuCount)
    const favoriteCount = toNonNegativeInt(track.statistics.favoriteCount)
    const commentCount = toNonNegativeInt(track.statistics.commentCount)
    const likeCount = toNonNegativeInt(track.statistics.likeCount)
    if (playCount !== undefined) stats.playCount = playCount
    if (danmakuCount !== undefined) stats.danmakuCount = danmakuCount
    if (favoriteCount !== undefined) stats.favoriteCount = favoriteCount
    if (commentCount !== undefined) stats.commentCount = commentCount
    if (likeCount !== undefined) stats.likeCount = likeCount
    if (Object.keys(stats).length > 0) sanitized.statistics = stats
  }
  if (track.acquisition) {
    const acquiredAtMs = toNonNegativeInt(track.acquisition.acquiredAtMs)
    if (acquiredAtMs !== undefined) {
      sanitized.acquisition = {
        accountId: track.acquisition.accountId,
        accountName: track.acquisition.accountName,
        acquiredAtMs,
      }
    }
  }
  return sanitized
}

export function sanitizeCustomTrackForApi(
  definition: Pick<
    CustomTrackDefinition,
    'version' | 'recipe' | 'creator' | 'sourceCredits' | 'createdAtMs'
  >,
): UpsertCustomTrackPayload {
  return {
    version: toPositiveInt(definition.version) ?? 1,
    recipe: definition.recipe.map((segment) => ({
      sourceTrackId: segment.sourceTrackId,
      startMs: toNonNegativeInt(segment.startMs) ?? 0,
      endMs: toNonNegativeInt(segment.endMs) ?? 1,
    })),
    creator: {
      id: definition.creator.id,
      displayName: definition.creator.displayName,
    },
    sourceCredits: definition.sourceCredits.map((credit) => ({
      pluginId: credit.pluginId,
      artistName: credit.artistName,
      ...(credit.artistId ? { artistId: credit.artistId } : {}),
    })),
    createdAtMs: toNonNegativeInt(definition.createdAtMs) ?? 0,
  }
}

export function toUpsertTrackPayload(
  record: LibraryTrackRecord,
  customTrack?: CustomTrackDefinition,
): UpsertTrackPayload {
  const payload: UpsertTrackPayload = {
    track: sanitizeTrackForApi(record.track),
  }
  if (record.customName) payload.customName = record.customName
  const favoritedAtMs = toNonNegativeInt(record.favoritedAtMs)
  if (favoritedAtMs !== undefined) payload.favoritedAtMs = favoritedAtMs
  const addedAtMs = toNonNegativeInt(record.addedAtMs)
  if (addedAtMs !== undefined) payload.addedAtMs = addedAtMs
  if (customTrack) {
    payload.customTrack = sanitizeCustomTrackForApi(customTrack)
  }
  return payload
}

export function toUpsertHistoryPayload(entry: PlaybackHistoryEntry): ImportHistoryPayload {
  const payload: ImportHistoryPayload = {
    trackId: entry.trackId,
    startedAtMs: toNonNegativeInt(entry.startedAtMs) ?? 0,
    updatedAtMs: toNonNegativeInt(entry.updatedAtMs) ?? 0,
    positionMs: toNonNegativeInt(entry.positionMs) ?? 0,
    completed: Boolean(entry.completed),
  }
  if (entry.id) payload.id = entry.id
  const durationMs = toNonNegativeInt(entry.durationMs)
  if (durationMs !== undefined) payload.durationMs = durationMs
  const completedAtMs = toNonNegativeInt(entry.completedAtMs)
  if (completedAtMs !== undefined) payload.completedAtMs = completedAtMs
  const playCount = toPositiveInt(entry.playCount)
  if (playCount !== undefined) payload.playCount = playCount
  const customTrackVersion = toPositiveInt(entry.customTrackVersion)
  if (customTrackVersion !== undefined) payload.customTrackVersion = customTrackVersion
  return payload
}

export function toLocalLibrarySnapshot(server: ServerLibrarySnapshot): LocalMusicLibrarySnapshot {
  return {
    schemaVersion: LOCAL_MUSIC_LIBRARY_SCHEMA_VERSION,
    profile: { ...server.profile },
    settings: { historyLimit: server.settings.historyLimit },
    tracks: server.tracks.map((record) => ({
      track: record.track,
      customName: record.customName,
      customTags: [],
      favoritedAtMs: record.favoritedAtMs,
      addedAtMs: record.addedAtMs,
      updatedAtMs: record.updatedAtMs,
    })),
    playlists: server.playlists.map((playlist): MusicPlaylist => ({
      id: playlist.id,
      name: playlist.name,
      description: playlist.description,
      coverId: playlist.coverId,
      trackIds: [...playlist.trackIds],
      createdAtMs: playlist.createdAtMs,
      updatedAtMs: playlist.updatedAtMs,
    })),
    history: server.history.map((entry) => ({ ...entry })),
    customTracks: server.customTracks.map((asset) => ({
      trackId: asset.trackId,
      version: asset.version,
      materialCollectionId: '',
      recipe: asset.recipe.map((segment) => ({ ...segment })),
      compiledSegments: [],
      creator: { ...asset.creator },
      sourceCredits: asset.sourceCredits.map((credit) => ({ ...credit })),
      createdAtMs: asset.createdAtMs,
    })),
  }
}

export function buildLibraryImportPayload(
  snapshot: LocalMusicLibrarySnapshot,
): LibraryImportPayload {
  const tracks = snapshot.tracks.map((record) => toUpsertTrackPayload(record))
  const customTracks: ServerCustomTrackAsset[] = snapshot.customTracks.map((definition) => ({
    trackId: definition.trackId,
    ...sanitizeCustomTrackForApi(definition),
  }))
  const playlists: ImportPlaylistPayload[] = snapshot.playlists.map((playlist) => ({
    id: playlist.id,
    name: playlist.name,
    ...(playlist.description ? { description: playlist.description } : {}),
    ...(playlist.coverId ? { coverId: playlist.coverId } : {}),
    trackIds: [...playlist.trackIds],
    ...(toNonNegativeInt(playlist.createdAtMs) !== undefined
      ? { createdAtMs: toNonNegativeInt(playlist.createdAtMs) }
      : {}),
    ...(toNonNegativeInt(playlist.updatedAtMs) !== undefined
      ? { updatedAtMs: toNonNegativeInt(playlist.updatedAtMs) }
      : {}),
  }))
  const history = snapshot.history.map(toUpsertHistoryPayload)

  return {
    ...(snapshot.profile?.displayName ? { displayName: snapshot.profile.displayName } : {}),
    settings: { historyLimit: snapshot.settings.historyLimit },
    tracks,
    customTracks,
    playlists,
    history,
  }
}

/**
 * Read-only inspection of existing browser `localStorage` data under
 * `any-music:web:local-library:v1` for explicit one-time migration import.
 */
export function inspectImportableBrowserLibrary(): LocalLibraryImportInspection {
  let raw: unknown
  try {
    raw = webStorage.read<unknown>(LOCAL_MUSIC_LIBRARY_STORAGE_KEY)
  } catch {
    return { status: 'blocked', reason: '无法读取浏览器本地资料库，请检查存储状态。' }
  }

  const report = inspectLocalMusicLibrary(raw)
  if (report.status === 'absent' || report.status === 'empty') {
    return { status: 'absent' }
  }
  if (report.status === 'blocked') {
    return {
      status: 'blocked',
      reason: '浏览器本地资料库包含异常或悬空引用，已阻止自动导入。',
    }
  }

  const snapshot = raw as LocalMusicLibrarySnapshot
  const payload = buildLibraryImportPayload(snapshot)
  return {
    status: 'ready',
    counts: {
      tracks: payload.tracks.length,
      playlists: payload.playlists.length,
      history: payload.history.length,
      customTracks: payload.customTracks.length,
    },
    payload,
  }
}
