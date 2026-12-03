import {
  configureWorkbenchRuntime,
  createWorkbenchModuleDirectory,
} from '@any-music/music-workbench'

import testHighToneAsset from '../assets/test-high-tone.wav?url'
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
  const mediaUrls = {
    tone: new URL(testTrackAsset, document.baseURI),
    'high-tone': new URL(testHighToneAsset, document.baseURI),
  }
  configureWorkbenchRuntime({
    externalPlugins: 'none',
    storage: webStorage,
    http: createSameOriginMediaHttp(Object.values(mediaUrls), location.origin),
    builtInMusicSources: [createTestTrackSource(mediaUrls)],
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
