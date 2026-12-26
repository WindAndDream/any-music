import { GM_getValue, GM_setValue } from '$'
import { configureWorkbenchRuntime } from '@any-music/music-workbench'
import {
  createBackendMediaHttpClient,
  createBackendMusicSources,
  createBackendSessionStore,
  DEFAULT_LOCAL_BACKEND_URL,
  LOCAL_MUSIC_LIBRARY_STORAGE_KEY,
  parseBackendConnectionConfig,
  type BackendConfigStorage,
  type BackendSessionStore,
} from '@any-music/service-client'

import { builtInThemes, protectedStyles } from '../features/plugins/built-in-themes'
import {
  builtInFeatureModules,
  builtInUiThemes,
  builtInWorkbenchModules,
  loadTagManagement,
} from '../features/plugins/built-in-workbench-modules'
import { createGmServiceTransport } from './http/gm-service-transport'

const BACKEND_CONFIG_KEY = 'any-music:userscript:backend-config:v1'
const LEGACY_LIBRARY_KEY = `any-music:userscript:${LOCAL_MUSIC_LIBRARY_STORAGE_KEY}`

function createGmConfigStorage(): BackendConfigStorage {
  return {
    read() {
      try {
        return parseBackendConnectionConfig(GM_getValue<unknown>(BACKEND_CONFIG_KEY))
      } catch {
        /* ignore malformed GM backend config */
      }
      return undefined
    },
    write(config) {
      try {
        GM_setValue(BACKEND_CONFIG_KEY, {
          serverUrl: config.serverUrl,
          ...(config.mode ? { mode: config.mode } : {}),
          ...(config.token ? { token: config.token } : {}),
        })
      } catch {
        /* ignore GM storage write failure */
      }
    },
  }
}

export function createUserscriptBackendSession(onSessionChanged?: () => void): BackendSessionStore {
  return createBackendSessionStore({
    defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
    allowServerUrlEdit: true,
    persistToken: true,
    autoDiscoverLocalPort: true,
    transport: createGmServiceTransport(),
    configStorage: createGmConfigStorage(),
    selectionStorageKey: 'any-music:userscript:selected-accounts:v1',
    readImportableLocalLibrary: () => GM_getValue<unknown>(LEGACY_LIBRARY_KEY),
    onSessionChanged,
  })
}

export function configureUserscriptWorkbench(session: BackendSessionStore): void {
  configureWorkbenchRuntime({
    playlistCovers: session.getActivePlaylistCovers(),
    themes: builtInThemes,
    protectedStyles,
    externalPlugins: 'none',
    loadTagManagement,
    uiThemes: builtInUiThemes,
    modules: {
      runtime: 'userscript',
      form: 'desktop',
      directory: builtInWorkbenchModules,
      features: builtInFeatureModules,
    },
    storage: session.getActiveStorage(),
    http: createBackendMediaHttpClient(() => session.getApiClient()),
    builtInMusicSources: createBackendMusicSources(session.accountRuntime),
    subscribeSourceInvalidation: session.accountRuntime.subscribeSourceInvalidation,
    configureProxy() {},
    openLogin(_, platformId) {
      window.dispatchEvent(
        new CustomEvent('any-music:open-backend-account-login', { detail: platformId }),
      )
    },
    canHide: true,
  })
}
