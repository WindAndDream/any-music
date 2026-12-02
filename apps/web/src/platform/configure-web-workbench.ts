import {
  configureWorkbenchRuntime,
  createWorkbenchModuleDirectory,
} from '@any-music/music-workbench'

import testTrackAsset from '../assets/test-track.wav?url'
import { createTestTrackSource } from '../features/music-sources/test-track-source'
import {
  protectedStyles,
  webThemeComposition,
  webThemes,
} from '../features/plugins/built-in-themes'
import { createSameOriginMediaHttp } from './same-origin-media-http'
import { webStorage } from './web-storage'

export function configureWebWorkbench(): void {
  const mediaUrl = new URL(testTrackAsset, document.baseURI)
  configureWorkbenchRuntime({
    externalPlugins: 'none',
    storage: webStorage,
    http: createSameOriginMediaHttp(mediaUrl, location.origin),
    builtInMusicSources: [createTestTrackSource(mediaUrl.href)],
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
