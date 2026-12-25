import { createPinia } from 'pinia'
import { createApp, type App as VueApp } from 'vue'

import App from '../App.vue'
import { configureWebWorkbench } from '../platform/configure-web-workbench'
import { createWebSessionStore, type WebSessionStore } from '../platform/session-store'
import { detectRuntimeMode, type WebRuntimeMode } from './runtime-mode'

export interface MountWebWorkbenchOptions {
  session?: WebSessionStore
  autoOpenConnection?: boolean
}

export interface BootstrapWebWorkbenchOptions {
  baseUrl?: string | URL
  runtimeMode?: WebRuntimeMode
  autoOpenConnection?: boolean
  signal?: AbortSignal
}

export interface WebWorkbenchHandle {
  readonly session: WebSessionStore
  getApp(): VueApp | undefined
  unmount(): void
}

/**
 * Synchronously mounts the Classic workbench onto `target`.
 * Used directly by standalone tests or after a session store is already prepared.
 */
export function mountWebWorkbench(
  target: HTMLElement,
  options: MountWebWorkbenchOptions = {},
): VueApp {
  const ownsSession = !options.session
  const session =
    options.session ??
    createWebSessionStore({
      runtimeMode: 'standalone',
    })
  configureWebWorkbench({
    storage: session.getActiveStorage(),
    playlistCovers: session.getActivePlaylistCovers(),
    hasExplicitPlaylistCovers: true,
    extraMusicSources: session.getActiveServerSources(),
  })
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

/**
 * Async full-stack Web bootstrap:
 * 1. Detects runtime mode (`standalone` / `local-service` / `remote-service`).
 * 2. In `local-service`, hydrates authoritative SQLite library before initial mount.
 * 3. Remounts Classic with a fresh Pinia instance whenever the active storage
 *    transitions (connect / disconnect / reload / one-time local import).
 */
export async function bootstrapWebWorkbench(
  target: HTMLElement,
  options: BootstrapWebWorkbenchOptions = {},
): Promise<WebWorkbenchHandle> {
  const detected =
    options.runtimeMode !== undefined
      ? { mode: options.runtimeMode }
      : await detectRuntimeMode({ baseUrl: options.baseUrl, signal: options.signal })

  let mountedApp: VueApp | undefined
  let readyForRemount = false
  let disposed = false

  const autoOpenConnection =
    options.autoOpenConnection ??
    new URLSearchParams(window.location.search).get('connect') === 'remote'

  const session = createWebSessionStore({
    runtimeMode: detected.mode,
    baseUrl: options.baseUrl,
    onStorageActivated() {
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

  if (detected.mode === 'local-service') {
    await session.connect()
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
