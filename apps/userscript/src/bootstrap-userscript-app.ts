import { createPinia, disposePinia, type Pinia } from 'pinia'

import App from './App.vue'
import { protectedStyles } from './features/plugins/built-in-themes'
import {
  configureUserscriptWorkbench,
  createUserscriptBackendSession,
} from './platform/configure-userscript-workbench'
import { mountUserscriptApp, type MountedUserscriptApp } from './platform/dom/mount-userscript-app'
import type { UserscriptAppMountTarget } from './platform/dom/mount-userscript-launcher'

import appStyles from './styles/app.scss?inline'
import hostStyles from './styles/host.scss?inline'

/**
 * 首次展开后才组合 Vue、Pinia、共享样式并连接统一 Rust 后端服务。
 */
export async function mountExpandedUserscriptApp(target: UserscriptAppMountTarget) {
  let isDisposed = false
  let readyForRemount = false
  let mounted: MountedUserscriptApp | undefined
  let activePinia: Pinia | undefined

  const session = createUserscriptBackendSession(() => {
    if (!readyForRemount || isDisposed) return
    remount(false)
  })

  function mountCurrent(autoOpenConnection: boolean): MountedUserscriptApp | undefined {
    configureUserscriptWorkbench(session)
    const pinia = createPinia()
    activePinia = pinia
    const next = mountUserscriptApp(
      {
        rootComponent: App,
        rootProps: { session, autoOpenConnection },
        appPlugins: [pinia],
        styles: [hostStyles, protectedStyles, appStyles],
      },
      target,
    )
    if (!next) {
      disposePinia(pinia)
      activePinia = undefined
      return undefined
    }
    return next
  }

  function remount(autoOpenConnection: boolean): void {
    if (mounted) {
      mounted.app.unmount()
      mounted = undefined
    }
    if (activePinia) {
      disposePinia(activePinia)
      activePinia = undefined
    }
    if (isDisposed || !target.host.isConnected) return
    mounted = mountCurrent(autoOpenConnection)
  }

  const connected = await session.connect()
  if (isDisposed) {
    session.dispose()
    return undefined
  }

  mounted = mountCurrent(!connected)
  if (!mounted) {
    session.dispose()
    return undefined
  }
  readyForRemount = true

  return {
    get app() {
      return mounted!.app
    },
    host: mounted.host,
    unmount: () => {
      if (isDisposed) return
      isDisposed = true
      readyForRemount = false
      mounted?.unmount()
      mounted = undefined
      if (activePinia) {
        disposePinia(activePinia)
        activePinia = undefined
      }
      session.dispose()
    },
  }
}
