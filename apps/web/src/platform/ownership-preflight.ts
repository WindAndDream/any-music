import {
  inspectLocalMusicLibrary,
  LOCAL_MUSIC_LIBRARY_STORAGE_KEY,
} from '@any-music/music-workbench/storage'

import { webStorage } from './web-storage'

export function readBrowserOwnershipPreflight() {
  let raw: unknown
  try {
    raw = webStorage.read(LOCAL_MUSIC_LIBRARY_STORAGE_KEY)
  } catch {
    return { status: 'blocked', issues: { 'storage-unreadable': 1 } } as const
  }
  return inspectLocalMusicLibrary(raw)
}

export function showBrowserOwnershipPreflight(
  target: HTMLElement,
  url: Pick<Location, 'hostname' | 'protocol' | 'search'>,
): boolean {
  if (new URLSearchParams(url.search).get('preflight') !== 'ownership') return false
  const report =
    url.protocol === 'http:' && url.hostname === '127.0.0.1'
      ? readBrowserOwnershipPreflight()
      : { status: 'blocked', issues: { 'unsupported-origin': 1 } }
  const output = document.createElement('pre')
  output.className = 'ownership-preflight'
  output.tabIndex = 0
  output.textContent = JSON.stringify({ source: 'classic-library', ...report }, null, 2)
  target.replaceChildren(output)
  return true
}
