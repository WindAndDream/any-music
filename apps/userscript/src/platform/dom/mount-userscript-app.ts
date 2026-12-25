import { createApp } from 'vue'
import type { App, Component, Plugin } from 'vue'

import type { UserscriptAppMountTarget } from './mount-userscript-launcher'
import { USERSCRIPT_HOST_TAG_NAME } from './mount-userscript-launcher'
import { attachGeneratedShadowStyles } from './shadow-style-registry'

export interface MountUserscriptAppOptions {
  rootComponent: Component
  rootProps?: Record<string, unknown>
  appPlugins?: readonly Plugin[]
  styles?: readonly string[]
}

export interface MountedUserscriptApp {
  app: App<Element>
  host: HTMLElement
  unmount: () => void
}

export function mountUserscriptApp(
  options: MountUserscriptAppOptions,
  target?: UserscriptAppMountTarget,
): MountedUserscriptApp | undefined {
  if (!target && document.querySelector(USERSCRIPT_HOST_TAG_NAME)) return undefined

  const host = target?.host ?? document.createElement(USERSCRIPT_HOST_TAG_NAME)
  const shadowRoot = target?.shadowRoot ?? host.attachShadow({ mode: 'open' })
  if (target && !host.isConnected) return undefined

  const styleElement = document.createElement('style')
  const mountPoint = document.createElement('div')

  mountPoint.className = 'am-root'
  styleElement.textContent = options.styles?.join('\n') ?? ''
  shadowRoot.replaceChildren(styleElement, mountPoint)
  const detachGeneratedStyles = attachGeneratedShadowStyles(shadowRoot)
  if (!target) document.documentElement.append(host)

  const app = createApp(options.rootComponent, options.rootProps)
  for (const plugin of options.appPlugins ?? []) app.use(plugin)
  try {
    app.mount(mountPoint)
  } catch (error) {
    detachGeneratedStyles()
    shadowRoot.replaceChildren()
    throw error
  }

  const observer = target ? undefined : createHostObserver(host)
  let isUnmounted = false
  return {
    app,
    host,
    unmount: () => {
      if (isUnmounted) return
      isUnmounted = true
      observer?.disconnect()
      detachGeneratedStyles()
      app.unmount()
      host.remove()
    },
  }
}

function createHostObserver(host: HTMLElement): MutationObserver {
  const observer = new MutationObserver(() => {
    if (!document.documentElement.contains(host)) document.documentElement.append(host)
  })
  observer.observe(document.documentElement, { childList: true })
  return observer
}
