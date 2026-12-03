import { createEmptyLocalMusicLibrary } from '@any-music/core'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

import { showBrowserOwnershipPreflight } from '../../src/platform/ownership-preflight'

const key = 'any-music:web:local-library:v1'
const diagnostic = new URL('http://127.0.0.1:8787/index.html?preflight=ownership')
const profile = { id: 'local-user:fixture-profile', displayName: 'PROFILE-A' }
const creator = { id: 'local-user:fixture-imported', displayName: 'AUTHOR-B' }
const track = {
  id: 'TRACK-A',
  title: 'TITLE-A',
  artists: [{ name: 'ARTIST-A', id: 'SOURCE-ACCOUNT-A' }],
  source: { pluginId: 'SOURCE-A', mediaKind: 'audio', resourceId: 'RESOURCE-A' },
  durationMs: 2000,
}
const playlist = {
  id: 'PLAYLIST-A',
  name: 'TITLE-P',
  trackIds: [track.id, 'TRACK-B'],
  createdAtMs: 1,
  updatedAtMs: 1,
}

function library() {
  return {
    ...createEmptyLocalMusicLibrary(profile),
    tracks: [
      { track, addedAtMs: 1, updatedAtMs: 1 },
      {
        track: { ...track, id: 'TRACK-B', source: { ...track.source, mediaKind: 'custom' } },
        addedAtMs: 1,
        updatedAtMs: 1,
      },
    ],
    playlists: [playlist],
    history: [
      {
        id: 'HISTORY-A',
        trackId: 'TRACK-B',
        startedAtMs: 1,
        updatedAtMs: 1,
        positionMs: 0,
        completed: false,
      },
    ],
    customTracks: [
      {
        trackId: 'TRACK-B',
        version: 1,
        creator,
        createdAtMs: 1,
        recipe: [{ sourceTrackId: track.id, startMs: 0, endMs: 1000 }],
      },
    ],
  }
}

function run(raw?: string) {
  if (raw !== undefined) localStorage.setItem(key, raw)
  const before = Object.entries(localStorage)
  const set = vi.spyOn(Storage.prototype, 'setItem')
  const remove = vi.spyOn(Storage.prototype, 'removeItem')
  const clear = vi.spyOn(Storage.prototype, 'clear')
  const random = vi.spyOn(crypto, 'randomUUID')
  const target = document.createElement('div')
  expect(showBrowserOwnershipPreflight(target, diagnostic)).toBe(true)
  expect(Object.entries(localStorage)).toEqual(before)
  expect(set).not.toHaveBeenCalled()
  expect(remove).not.toHaveBeenCalled()
  expect(clear).not.toHaveBeenCalled()
  expect(random).not.toHaveBeenCalled()
  const output = target.textContent
  expect(output).not.toMatch(
    /PROFILE-A|fixture-profile|fixture-imported|AUTHOR-B|TITLE-|PLAYLIST-A|TRACK-A|TRACK-B|SOURCE-ACCOUNT-A|RESOURCE-A/,
  )
  return JSON.parse(output)
}

beforeEach(() => localStorage.setItem('any-music:web:other-fixture', 'KEEP-A'))
afterEach(() => {
  vi.restoreAllMocks()
  localStorage.clear()
})

it('reports an absent key without initializing the library', () => {
  expect(run()).toEqual({ source: 'classic-library', status: 'absent', ownership: 'none' })
})

it('recognizes an empty library with its existing browser profile', () => {
  expect(run(JSON.stringify(createEmptyLocalMusicLibrary(profile)))).toMatchObject({
    status: 'empty',
    ownership: 'browser-profile',
    counts: { tracks: 0, playlists: 0, playlistTrackReferences: 0, customTracks: 0, history: 0 },
  })
})

it('counts current data and accepts a distinct imported author', () => {
  expect(run(JSON.stringify(library()))).toMatchObject({
    status: 'checked',
    ownership: 'browser-profile',
    counts: { tracks: 2, playlists: 1, playlistTrackReferences: 2, customTracks: 1, history: 1 },
    issues: { 'owner-unassigned': 0, 'dangling-track-references': 0, 'invalid-custom-graph': 0 },
  })
})

it.each([undefined, createEmptyLocalMusicLibrary().profile])(
  'requires confirmation for a missing or unassigned profile',
  (storedProfile) => {
    expect(run(JSON.stringify({ ...library(), profile: storedProfile }))).toMatchObject({
      status: 'needs-confirmation',
      ownership: 'unassigned',
      issues: { 'owner-unassigned': 1 },
    })
  },
)

it('counts dangling playlist, recipe and history references before runtime cleanup', () => {
  const snapshot = library()
  snapshot.tracks = []
  expect(run(JSON.stringify(snapshot))).toMatchObject({
    status: 'blocked',
    counts: { playlists: 1, playlistTrackReferences: 2 },
    issues: { 'dangling-track-references': 5 },
  })
})

it('blocks a custom recipe cycle even when all referenced IDs exist', () => {
  const snapshot = library()
  snapshot.customTracks[0]!.recipe[0]!.sourceTrackId = 'TRACK-B'
  expect(run(JSON.stringify(snapshot))).toMatchObject({
    status: 'blocked',
    issues: { 'dangling-track-references': 0, 'invalid-custom-graph': 2 },
  })
})

it('blocks duplicate stable identities and malformed records', () => {
  const snapshot = library()
  expect(
    run(
      JSON.stringify({
        ...snapshot,
        tracks: [...snapshot.tracks, snapshot.tracks[0]],
        playlists: [...snapshot.playlists, { ...playlist, trackIds: [false] }],
      }),
    ),
  ).toMatchObject({
    status: 'blocked',
    issues: { 'duplicate-identities': 1, 'invalid-records': 1 },
  })
})

it.each([
  ['{', 'storage-unreadable'],
  ['null', 'invalid-structure'],
  [JSON.stringify({ ...library(), playlists: {} }), 'invalid-structure'],
  [JSON.stringify({ ...library(), schemaVersion: 100 }), 'unsupported-schema'],
])('blocks unreadable, damaged or unsupported storage (%#)', (raw, issue) => {
  expect(run(raw)).toMatchObject({ status: 'blocked', issues: { [issue]: 1 } })
})

it('gates diagnostics to the local origin before reading storage', () => {
  const target = document.createElement('div')
  const read = vi.spyOn(Storage.prototype, 'getItem')
  expect(showBrowserOwnershipPreflight(target, new URL('http://127.0.0.1:8787/'))).toBe(false)
  expect(
    showBrowserOwnershipPreflight(target, new URL('https://example.test/?preflight=ownership')),
  ).toBe(true)
  expect(target.textContent).toContain('unsupported-origin')
  expect(read).not.toHaveBeenCalled()
})
