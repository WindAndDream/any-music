import {
  createBackendSessionStore,
  LOCAL_MUSIC_LIBRARY_STORAGE_KEY,
  parseBackendConnectionConfig,
  type BackendConfigStorage,
  type BackendSessionStore,
  type ServiceTransport,
} from '@any-music/service-client'
import { createPinia } from 'pinia'
import { createApp, type App as VueApp } from 'vue'

import App from '../App.vue'
import { configureWebWorkbench } from '../platform/configure-web-workbench'
import { webStorage } from '../platform/web-storage'

const BACKEND_CONFIG_KEY = 'any-music:web:backend-config:v1'

export function createWebConfigStorage(): BackendConfigStorage {
  return {
    read() {
      try {
        const raw = localStorage.getItem(BACKEND_CONFIG_KEY)
        if (!raw) return undefined
        return parseBackendConnectionConfig(JSON.parse(raw), {
          requireRememberTokenForToken: true,
        })
      } catch {
        /* ignore malformed saved backend config */
      }
      return undefined
    },
    write(config) {
      try {
        localStorage.setItem(
          BACKEND_CONFIG_KEY,
          JSON.stringify({
            serverUrl: config.serverUrl,
            ...(config.mode ? { mode: config.mode } : {}),
            ...(config.rememberToken !== undefined ? { rememberToken: config.rememberToken } : {}),
            ...(config.rememberToken && config.token ? { token: config.token } : {}),
          }),
        )
      } catch {
        /* ignore storage quota failures */
      }
    },
  }
}

export interface MountWebWorkbenchOptions {
  session?: BackendSessionStore
  autoOpenConnection?: boolean
}

export interface BootstrapWebWorkbenchOptions {
  baseUrl?: string | URL
  transport?: ServiceTransport
  configStorage?: BackendConfigStorage
  autoOpenConnection?: boolean
  autoConnect?: boolean
}

export interface WebWorkbenchHandle {
  readonly session: BackendSessionStore
  getApp(): VueApp | undefined
  unmount(): void
}

export function mountWebWorkbench(
  target: HTMLElement,
  options: MountWebWorkbenchOptions = {},
): VueApp {
  const ownsSession = !options.session
  const session =
    options.session ??
    createBackendSessionStore({
      defaultServerUrl: window.location.origin,
      selectionStorageKey: 'any-music:web:selected-accounts:v1',
    })
  configureWebWorkbench(session)
  const app = createApp(App, {
    session,
    autoOpenConnection: options.autoOpenConnection ?? false,
  }).use(createPinia())
  app.config.throwUnhandledErrorInProduction = true
  app.mount(target)

  if (ownsSession) {
    const originalUnmount = app.unmount.bind(app)
    app.unmount = () => {
      session.dispose()
      return originalUnmount()
    }
  }
  return app
}

export async function bootstrapWebWorkbench(
  target: HTMLElement,
  options: BootstrapWebWorkbenchOptions = {},
): Promise<WebWorkbenchHandle> {
  const defaultServerUrl =
    options.baseUrl !== undefined
      ? typeof options.baseUrl === 'string'
        ? options.baseUrl
        : options.baseUrl.href
      : new URL('./', window.location.href).href

  let mountedApp: VueApp | undefined
  let readyForRemount = false
  let disposed = false

  const session = createBackendSessionStore({
    defaultServerUrl,
    allowServerUrlEdit: true,
    persistToken: false,
    allowRememberTokenToggle: true,
    autoDiscoverLocalPort: true,
    transport: options.transport,
    configStorage:
      options.configStorage ?? (options.baseUrl ? undefined : createWebConfigStorage()),
    selectionStorageKey: 'any-music:web:selected-accounts:v1',
    readImportableLocalLibrary: () => webStorage.read<unknown>(LOCAL_MUSIC_LIBRARY_STORAGE_KEY),
    onSessionChanged() {
      if (!readyForRemount || disposed) return
      remount()
    },
  })

  function remount(): void {
    if (mountedApp) {
      mountedApp.unmount()
      mountedApp = undefined
    }
    if (disposed) return
    mountedApp = mountWebWorkbench(target, {
      session,
      autoOpenConnection: false,
    })
  }

  let autoOpenConnection = options.autoOpenConnection ?? false
  if (options.autoConnect !== false) {
    const connected = await session.connect()
    if (!connected && !autoOpenConnection && session.runtimeMode.value === 'remote-service') {
      autoOpenConnection = true
    }
  }

  if (!disposed) {
    mountedApp = mountWebWorkbench(target, {
      session,
      autoOpenConnection,
    })
    readyForRemount = true
  }

  return {
    session,
    getApp: () => mountedApp,
    unmount(): void {
      if (disposed) return
      disposed = true
      readyForRemount = false
      session.dispose()
      if (mountedApp) {
        mountedApp.unmount()
        mountedApp = undefined
      }
    },
  }
}
