import type { MusicSourcePlugin } from '@any-music/core'
import {
  configureWorkbenchRuntime,
  createWorkbenchModuleDirectory,
  type StableValueStorage,
} from '@any-music/music-workbench'

import testHighToneAsset from '../assets/test-high-tone.wav?url'
import testTrackAsset from '../assets/test-track.wav?url'
import { createTestTrackSource } from '../features/music-sources/test-track-source'
import {
  protectedStyles,
  webThemeComposition,
  webThemes,
} from '../features/plugins/built-in-themes'
import {
  createWebStandalonePlaylistCoverCache,
  type PlaylistCoverCache,
} from './playlist-cover-cache'
import { createSameOriginMediaHttp } from './same-origin-media-http'
import { webStorage } from './web-storage'

export interface ConfigureWebWorkbenchOptions {
  storage?: StableValueStorage
  playlistCovers?: PlaylistCoverCache
  hasExplicitPlaylistCovers?: boolean
  extraMusicSources?: readonly MusicSourcePlugin[]
}

export function configureWebWorkbench(options: ConfigureWebWorkbenchOptions = {}): void {
  const mediaUrls = {
    tone: new URL(testTrackAsset, document.baseURI),
    'high-tone': new URL(testHighToneAsset, document.baseURI),
  }
  const playlistCovers = options.hasExplicitPlaylistCovers
    ? options.playlistCovers
    : (options.playlistCovers ?? createWebStandalonePlaylistCoverCache())
  configureWorkbenchRuntime({
    externalPlugins: 'none',
    storage: options.storage ?? webStorage,
    playlistCovers,
    http: createSameOriginMediaHttp(Object.values(mediaUrls), location.origin),
    builtInMusicSources: [createTestTrackSource(mediaUrls), ...(options.extraMusicSources ?? [])],
    configureProxy() {},
    openLogin() {},
    uiThemes: webThemes,
    themes: webThemeComposition,
    protectedStyles,
    modules: {
      runtime: 'web',
      form: 'desktop',
      directory: createWorkbenchModuleDirectory('web', [], webThemes),
    },
  })
}
