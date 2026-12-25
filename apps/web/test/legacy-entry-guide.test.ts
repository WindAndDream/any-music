import { afterEach, expect, it, vi } from 'vitest'
import { createApp, type App } from 'vue'

import { resolveLegacyEntryTarget } from '../src/features/server-connection/legacy-redirect'
import LegacyEntryGuide from '../src/features/server-connection/LegacyEntryGuide.vue'

let app: App | undefined
let target: HTMLElement | undefined

afterEach(() => {
  app?.unmount()
  app = undefined
  target?.remove()
  target = undefined
})

it('resolves local and remote compatibility redirect targets', () => {
  expect(
    resolveLegacyEntryTarget({
      hostname: '127.0.0.1',
      pathname: '/local-playlists.html',
      search: '',
    }),
  ).toEqual({
    isLocal: true,
    targetHref: './index.html',
    shouldAutoRedirect: true,
  })

  expect(
    resolveLegacyEntryTarget({
      hostname: 'example.test',
      pathname: '/music/remote.html',
      search: '',
    }),
  ).toEqual({
    isLocal: false,
    targetHref: './index.html?connect=remote',
    shouldAutoRedirect: true,
  })

  expect(
    resolveLegacyEntryTarget({
      hostname: 'example.test',
      pathname: '/music/remote.html',
      search: '?stay=1',
    }),
  ).toEqual({
    isLocal: false,
    targetHref: './index.html?connect=remote',
    shouldAutoRedirect: false,
  })
})

it('navigates automatically on mount unless stay=1 is requested', () => {
  target = document.createElement('div')
  document.body.append(target)
  const navigate = vi.fn()

  app = createApp(LegacyEntryGuide, {
    target: { isLocal: false, targetHref: './index.html?connect=remote', shouldAutoRedirect: true },
    navigate,
  })
  app.mount(target)
  expect(navigate).toHaveBeenCalledWith('./index.html?connect=remote')
  expect(target.querySelector('a')?.getAttribute('href')).toBe('./index.html?connect=remote')

  app.unmount()
  navigate.mockClear()

  app = createApp(LegacyEntryGuide, {
    target: { isLocal: true, targetHref: './index.html', shouldAutoRedirect: false },
    navigate,
  })
  app.mount(target)
  expect(navigate).not.toHaveBeenCalled()
  expect(target.textContent).toContain('本机 SQLite 入口已合并至 Classic 工作台')
})
