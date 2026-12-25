import {
  configureWorkbenchRuntime,
  createWorkbenchModuleDirectory,
} from '@any-music/music-workbench'
import { createTagManagementModule } from '@any-music/plugin-tag-management'
import {
  createBackendMediaHttpClient,
  createBackendMusicSources,
  createBackendSourceModules,
  type BackendSessionStore,
} from '@any-music/service-client'

import {
  protectedStyles,
  webThemeComposition,
  webThemes,
} from '../features/plugins/built-in-themes'

export const loadTagManagement = () => import('@any-music/plugin-tag-management/vue')

export function configureWebWorkbench(session: BackendSessionStore): void {
  const features = [...createBackendSourceModules('web'), createTagManagementModule('web')]
  configureWorkbenchRuntime({
    externalPlugins: 'none',
    storage: session.getActiveStorage(),
    playlistCovers: session.getActivePlaylistCovers(),
    http: createBackendMediaHttpClient(() => session.getApiClient()),
    builtInMusicSources: createBackendMusicSources(session.accountRuntime),
    subscribeSourceInvalidation: session.accountRuntime.subscribeSourceInvalidation,
    loadTagManagement,
    configureProxy() {},
    openLogin(_, platformId) {
      window.dispatchEvent(
        new CustomEvent('any-music:open-backend-account-login', { detail: platformId }),
      )
    },
    uiThemes: webThemes,
    themes: webThemeComposition,
    protectedStyles,
    modules: {
      runtime: 'web',
      form: 'desktop',
      features,
      directory: createWorkbenchModuleDirectory('web', features, webThemes),
    },
  })
}
