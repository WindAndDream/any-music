import {
  createBackendSessionStore,
  createFetchTransport,
  DEFAULT_LOCAL_BACKEND_URL,
  type BackendConfigStorage,
  type BackendSessionStore,
} from '@any-music/service-client'

const BACKEND_CONFIG_KEY = 'any-music:tauri:backend-config:v1'

function createTauriConfigStorage(): BackendConfigStorage {
  return {
    read() {
      try {
        if (typeof localStorage === 'undefined') return undefined
        const raw = localStorage.getItem(BACKEND_CONFIG_KEY)
        if (!raw) return undefined
        const parsed = JSON.parse(raw) as unknown
        if (parsed && typeof parsed === 'object' && 'serverUrl' in parsed) {
          const record = parsed as { serverUrl?: unknown; token?: unknown }
          if (typeof record.serverUrl === 'string' && record.serverUrl.trim()) {
            return {
              serverUrl: record.serverUrl.trim(),
              ...(typeof record.token === 'string' && record.token.trim()
                ? { token: record.token.trim() }
                : {}),
            }
          }
        }
      } catch {
        /* ignore malformed saved config */
      }
      return undefined
    },
    write(config) {
      try {
        if (typeof localStorage === 'undefined') return
        localStorage.setItem(
          BACKEND_CONFIG_KEY,
          JSON.stringify({
            serverUrl: config.serverUrl,
            ...(config.token ? { token: config.token } : {}),
          }),
        )
      } catch {
        /* ignore storage quota failures */
      }
    },
  }
}

const sessionListeners = new Set<() => void>()

export function onTauriBackendSessionChanged(listener: () => void): () => void {
  sessionListeners.add(listener)
  return () => sessionListeners.delete(listener)
}

export const tauriBackendSession: BackendSessionStore = createBackendSessionStore({
  defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
  allowServerUrlEdit: true,
  persistToken: true,
  autoDiscoverLocalPort: true,
  transport: createFetchTransport({ clientHeader: 'tauri' }),
  configStorage: createTauriConfigStorage(),
  selectionStorageKey: 'any-music:tauri:backend-selected-accounts:v1',
  onSessionChanged() {
    for (const listener of sessionListeners) listener()
  },
})
