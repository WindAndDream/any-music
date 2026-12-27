import { AppError } from '@any-music/core'
import type { ServiceTransport, ServiceTransportResponse } from '@any-music/service-client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import {
  bootstrapWebWorkbench,
  createWebConfigStorage,
  type WebWorkbenchHandle,
} from '../src/app/mount-workbench'

let handle: WebWorkbenchHandle | undefined

beforeEach(() => {
  Object.defineProperty(window, 'matchMedia', {
    writable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener() {},
      removeListener() {},
      addEventListener() {},
      removeEventListener() {},
      dispatchEvent: () => false,
    }),
  })
  if (typeof globalThis.ResizeObserver === 'undefined') {
    globalThis.ResizeObserver = class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  }
})

afterEach(() => {
  handle?.unmount()
  handle = undefined
  document.body.innerHTML = ''
  localStorage.clear()
})

function createMockBackendTransport(): ServiceTransport {
  return {
    async send(req): Promise<ServiceTransportResponse> {
      const { pathname } = new URL(req.url)
      if (pathname.endsWith('/api/v1/health')) {
        return {
          status: 200,
          headers: { 'content-type': 'application/json' },
          text: JSON.stringify({ status: 'ok', mode: 'local-service', schemaVersion: 4 }),
        }
      }
      if (pathname.endsWith('/api/v1/library')) {
        return {
          status: 200,
          headers: { 'content-type': 'application/json', etag: '"lib-1"' },
          text: JSON.stringify({
            schemaVersion: 4,
            revision: 1,
            profile: { id: 'web-local', displayName: 'Web User' },
            settings: { historyLimit: 500 },
            tracks: [],
            playlists: [],
            history: [],
            customTracks: [],
          }),
        }
      }
      if (pathname.endsWith('/api/v1/namespaces/workbench')) {
        return {
          status: 200,
          headers: { 'content-type': 'application/json' },
          text: JSON.stringify({ namespace: 'workbench', entries: [] }),
        }
      }
      if (pathname.endsWith('/api/v1/accounts')) {
        return {
          status: 200,
          headers: { 'content-type': 'application/json' },
          text: JSON.stringify({
            accounts: [
              {
                id: 'bili-1',
                platformId: 'bilibili',
                name: 'B站主号',
                platformUserId: '10086',
                platformNickname: 'BiliUser',
                status: 'ready',
                state: {
                  login: 'signed-in',
                  verification: 'not-required',
                  connection: 'available',
                },
                enabled: true,
                authentication: 'credential',
                userAgent: 'TestUA',
                pending: false,
                createdAtMs: 1,
                updatedAtMs: 1,
              },
            ],
          }),
        }
      }
      return {
        status: 200,
        headers: { 'content-type': 'application/json' },
        text: JSON.stringify({}),
      }
    },
  }
}

function queryDeep<T extends Element>(root: ParentNode, selector: string): T | null {
  const direct = root.querySelector<T>(selector)
  if (direct) return direct
  for (const el of root.querySelectorAll('*')) {
    if (el.shadowRoot) {
      const nested = queryDeep<T>(el.shadowRoot, selector)
      if (nested) return nested
    }
  }
  return null
}

function collectDeepText(root: ParentNode): string {
  let text = ''
  for (const node of root.childNodes) {
    if (node.nodeType === Node.TEXT_NODE) {
      text += node.textContent ?? ''
    } else if (node instanceof Element) {
      text += collectDeepText(node)
      if (node.shadowRoot) text += collectDeepText(node.shadowRoot)
    }
  }
  return text
}

describe('Web unified backend workbench', () => {
  it('mounts Classic with Bilibili & NetEase platform selection, account switcher, and tag management', async () => {
    const root = document.createElement('div')
    document.body.append(root)

    handle = await bootstrapWebWorkbench(root, {
      baseUrl: 'http://127.0.0.1:8787/',
      transport: createMockBackendTransport(),
    })

    expect(handle.session.isConnected.value).toBe(true)
    expect(handle.session.runtimeMode.value).toBe('local-service')
    expect(handle.session.accountRuntime.accounts.value).toHaveLength(1)

    // Top bar platform picker loads with Classic theme (inside ThemeHost shadowRoot) and shows 哔哩哔哩 and 网易云音乐.
    const pickerButton = await vi.waitFor(
      () => {
        const button = queryDeep<HTMLButtonElement>(root, 'button[aria-label^="切换音乐平台"]')
        expect(button).not.toBeNull()
        return button!
      },
      { timeout: 3_000 },
    )
    expect(pickerButton.textContent).toContain('哔哩哔哩')
    pickerButton.click()
    await vi.waitFor(() => {
      const text = collectDeepText(root)
      expect(text).toContain('哔哩哔哩')
      expect(text).toContain('网易云音乐')
    })

    // Opening the Desktop-aligned add-account flow renders inside the protected ShadowRoot with host styles and scope ID.
    window.dispatchEvent(
      new CustomEvent('any-music:open-backend-account-login', { detail: 'netease' }),
    )
    const addPath = await vi.waitFor(
      () => {
        const element = queryDeep<HTMLElement>(root, 'nav[aria-label="账号管理路径"]')
        expect(element).not.toBeNull()
        return element!
      },
      { timeout: 3_000 },
    )
    const scopeAttr = [...addPath.attributes].find((attr) => attr.name.startsWith('data-v-'))?.name
    expect(scopeAttr).toBeDefined()
    const shadowRoot = addPath.getRootNode()
    expect(shadowRoot).toBeInstanceOf(ShadowRoot)
    expect((shadowRoot as ShadowRoot).querySelector('style')).not.toBeNull()
    expect(collectDeepText(root)).toContain('添加并登录')
  })

  it('persists Web endpoint mode and opt-in remembered token across restarts', async () => {
    const storage = createWebConfigStorage()
    storage.write({
      serverUrl: 'https://cloud.example.com',
      mode: 'custom',
      rememberToken: false,
      token: 'must-not-be-stored',
    })
    expect(storage.read()).toEqual({
      serverUrl: 'https://cloud.example.com',
      mode: 'custom',
      rememberToken: false,
    })

    const root = document.createElement('div')
    document.body.append(root)
    const unreachableTransport: ServiceTransport = {
      async send(): Promise<ServiceTransportResponse> {
        throw new AppError('network-error', 'Failed to fetch')
      },
    }

    handle = await bootstrapWebWorkbench(root, {
      baseUrl: 'http://127.0.0.1:8787/',
      transport: unreachableTransport,
      configStorage: storage,
    })

    expect(handle.session.allowRememberTokenToggle).toBe(true)
    expect(handle.session.serverUrl.value).toBe('https://cloud.example.com')
    expect(handle.session.endpointMode.value).toBe('custom')
    expect(handle.session.startupAlert.value).toMatchObject({
      reason: 'unreachable',
      targetUrl: 'https://cloud.example.com',
    })

    await handle.session.connect({
      serverUrl: 'https://cloud.example.com',
      token: 'remembered-web-token',
      rememberToken: true,
    })
    expect(storage.read()).toEqual({
      serverUrl: 'https://cloud.example.com',
      mode: 'custom',
      rememberToken: true,
      token: 'remembered-web-token',
    })
  })

  it('shows actionable top startup alert on failure with retry, settings, and clean dismiss', async () => {
    const storage = createWebConfigStorage()
    storage.write({
      serverUrl: 'https://cloud.example.com',
      mode: 'custom',
    })

    let failHealth = true
    const mockBackend = createMockBackendTransport()
    const flakyTransport: ServiceTransport = {
      async send(req): Promise<ServiceTransportResponse> {
        if (failHealth) {
          throw new AppError('network-error', 'Failed to fetch')
        }
        return mockBackend.send(req)
      },
    }

    const root = document.createElement('div')
    document.body.append(root)

    handle = await bootstrapWebWorkbench(root, {
      baseUrl: 'http://127.0.0.1:8787/',
      transport: flakyTransport,
      configStorage: storage,
    })

    const alertCard = await vi.waitFor(
      () => {
        const el = queryDeep<HTMLElement>(root, '.backend-startup-alert__card')
        expect(el).not.toBeNull()
        return el!
      },
      { timeout: 3_000 },
    )
    expect(alertCard.dataset.reason).toBe('unreachable')
    expect(alertCard.textContent).toContain('后端接口不可达')
    expect(alertCard.textContent).toContain('https://cloud.example.com')
    // No duplicate AppToast for the same startup failure.
    expect(queryDeep(root, '.app-toast__message')).toBeNull()

    // Protected ShadowRoot carries the host styles for the alert component.
    const alertShadow = alertCard.getRootNode()
    expect(alertShadow).toBeInstanceOf(ShadowRoot)
    expect((alertShadow as ShadowRoot).querySelector('style')).not.toBeNull()

    // Dismissing the startup alert leaves no leftover error AppToast.
    const dismissButton = [...alertCard.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '关闭',
    )
    expect(dismissButton).toBeDefined()
    dismissButton!.click()
    await vi.waitFor(() => {
      expect(handle!.session.startupAlert.value).toBeUndefined()
      expect(queryDeep(root, '.backend-startup-alert__card')).toBeNull()
      expect(queryDeep(root, '.app-toast__message')).toBeNull()
    })

    // Trigger failure again, then verify "修改接口" opens backend settings and dismisses the top alert.
    await handle.session.connect()
    const secondCard = await vi.waitFor(() => {
      const el = queryDeep<HTMLElement>(root, '.backend-startup-alert__card')
      expect(el).not.toBeNull()
      return el!
    })
    const settingsButton = [...secondCard.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '修改接口',
    )
    expect(settingsButton).toBeDefined()
    settingsButton!.click()
    await vi.waitFor(() => {
      expect(handle!.session.startupAlert.value).toBeUndefined()
      expect(queryDeep(root, '.backend-connection')).not.toBeNull()
    })

    // Trigger failure again, recover backend, and verify "重试" connects and clears the alert.
    await handle.session.connect()
    const thirdCard = await vi.waitFor(() => {
      const el = queryDeep<HTMLElement>(root, '.backend-startup-alert__card')
      expect(el).not.toBeNull()
      return el!
    })
    failHealth = false
    const retryButton = [...thirdCard.querySelectorAll<HTMLButtonElement>('button')].find(
      (btn) => btn.textContent?.trim() === '重试',
    )
    expect(retryButton).toBeDefined()
    retryButton!.click()
    await vi.waitFor(() => {
      expect(handle!.session.isConnected.value).toBe(true)
      expect(handle!.session.startupAlert.value).toBeUndefined()
      expect(queryDeep(root, '.backend-startup-alert__card')).toBeNull()
    })
  })

  it('auto-dismisses connected sync error toasts (e.g. AM-1001) after 5 seconds', async () => {
    const baseTransport = createMockBackendTransport()
    const syncFailTransport: ServiceTransport = {
      async send(req): Promise<ServiceTransportResponse> {
        if (req.method === 'PUT' && new URL(req.url).pathname.includes('/api/v1/namespaces/')) {
          return {
            status: 400,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({
              error: {
                code: 'invalid-input',
                statusCode: 'AM-1001',
                category: 'common',
                message: '曲目来源标识无效。',
                severity: 'warning',
                isRetryable: false,
              },
            }),
          }
        }
        return baseTransport.send(req)
      },
    }

    const root = document.createElement('div')
    document.body.append(root)

    handle = await bootstrapWebWorkbench(root, {
      baseUrl: 'http://127.0.0.1:8787/',
      transport: syncFailTransport,
    })

    // Wait for initial Classic mount before activating fake timers.
    await vi.waitFor(
      () => {
        expect(queryDeep(root, 'button[aria-label^="切换音乐平台"]')).not.toBeNull()
      },
      { timeout: 3_000 },
    )

    vi.useFakeTimers()
    try {
      handle.session.getActiveStorage().write('search-test', { query: 'invalid' })
      await handle.session.flushPendingWrites()
      await vi.advanceTimersByTimeAsync(0)

      const toastMessage = queryDeep<HTMLElement>(root, '.app-toast__message')
      expect(toastMessage?.textContent).toContain('曲目来源标识无效。（错误码：AM-1001）')

      const toastContainer = toastMessage!.closest<HTMLElement>('.app-toast')!
      await vi.advanceTimersByTimeAsync(4000)
      toastContainer.dispatchEvent(new MouseEvent('mouseenter'))
      await vi.advanceTimersByTimeAsync(10_000)
      expect(queryDeep<HTMLElement>(root, '.app-toast__message')?.textContent).toContain(
        '曲目来源标识无效。（错误码：AM-1001）',
      )

      toastContainer.dispatchEvent(new MouseEvent('mouseleave'))
      await vi.advanceTimersByTimeAsync(1000)
      // Allow Vue <Transition name="am-toast"> leave frames / 240ms transition to finish removing the node.
      await vi.advanceTimersByTimeAsync(300)
      expect(queryDeep(root, '.app-toast__message')).toBeNull()
    } finally {
      vi.useRealTimers()
    }
  })
})
