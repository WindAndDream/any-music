import { AppError } from '@any-music/core'
import { describe, expect, it, vi } from 'vitest'
import { createSSRApp, effectScope, h } from 'vue'
import { renderToString } from 'vue/server-renderer'

import {
  BackendAccountRuntime,
  createBackendMediaHttpClient,
  createBackendMusicSources,
  createBackendSessionStore,
  createServiceApiClient,
  DEFAULT_LOCAL_BACKEND_URL,
  type BackendConnectionConfig,
  type ServiceTransport,
  type ServiceTransportResponse,
} from '../src/index'
import {
  BackendAccountSettingsOverlay,
  BackendAccountSettingsPanel,
  BackendAccountSwitchDialog,
  BackendConnectionPanel,
  useBackendAccountSettings,
} from '../src/vue'

describe('@any-music/service-client', () => {
  it('routes bilibili search and media grant resolution through the unified backend API', async () => {
    const requests: Array<{ url: string; method: string; body?: string }> = []
    const transport: ServiceTransport = {
      async send(req): Promise<ServiceTransportResponse> {
        requests.push({
          url: req.url,
          method: req.method,
          body: typeof req.body === 'string' ? req.body : undefined,
        })
        if (req.url.endsWith('/api/v1/accounts') && req.method === 'GET') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({
              accounts: [
                {
                  id: 'acc-1',
                  platformId: 'bilibili',
                  name: '主号',
                  platformUserId: '42',
                  platformNickname: 'Tester',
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
        if (req.url.endsWith('/api/v1/accounts/acc-1/http')) {
          const payload = JSON.parse(String(req.body)) as { url: string }
          if (payload.url.includes('/x/web-interface/nav')) {
            return {
              status: 200,
              headers: { 'content-type': 'application/json' },
              text: JSON.stringify({
                status: 200,
                statusText: 'OK',
                headers: 'content-type: application/json\r\n',
                body: JSON.stringify({
                  code: 0,
                  data: {
                    isLogin: true,
                    mid: 42,
                    uname: 'Tester',
                    face: 'https://i0.hdslb.com/a.jpg',
                    wbi_img: {
                      img_url: 'https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png',
                      sub_url: 'https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png',
                    },
                  },
                }),
                isBinary: false,
              }),
            }
          }
          if (payload.url.includes('/x/player/playurl')) {
            return {
              status: 200,
              headers: { 'content-type': 'application/json' },
              text: JSON.stringify({
                status: 200,
                statusText: 'OK',
                headers: 'content-type: application/json\r\n',
                body: JSON.stringify({
                  code: 0,
                  data: {
                    timelength: 120_000,
                    dash: {
                      audio: [
                        {
                          id: 30280,
                          bandwidth: 192000,
                          mimeType: 'audio/mp4',
                          codecs: 'mp4a.40.2',
                          baseUrl: 'https://upos-sz-mirror.bilivideo.com/audio.m4s',
                          backupUrl: [],
                        },
                      ],
                    },
                  },
                }),
                isBinary: false,
              }),
            }
          }
        }
        if (req.url.endsWith('/api/v1/media/grants') && req.method === 'POST') {
          return {
            status: 201,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({
              grantId: 'grant-99',
              url: 'api/v1/media/grant-99',
            }),
          }
        }
        if (req.url.endsWith('/api/v1/media/grants/grant-99') && req.method === 'DELETE') {
          return { status: 204, headers: {} }
        }
        if (req.url.endsWith('/api/v1/media/grant-99') && req.method === 'GET') {
          return {
            status: 206,
            headers: { 'content-type': 'audio/mp4', 'content-range': 'bytes 0-3/4' },
            bytes: new Uint8Array([1, 2, 3, 4]),
          }
        }
        throw new Error(`Unexpected request: ${req.method} ${req.url}`)
      },
    }

    const client = createServiceApiClient({ baseUrl: 'http://127.0.0.1:8787/', transport })
    const runtime = new BackendAccountRuntime({ getClient: () => client })
    await runtime.refresh()

    const [bilibili] = createBackendMusicSources(runtime, { platforms: ['bilibili'] })
    expect(bilibili).toBeDefined()

    const media = await bilibili!.resolveMedia({
      id: 'bilibili:video:BV1xx411c7mD',
      title: 'Test Song',
      artists: [{ name: 'Tester' }],
      source: {
        pluginId: 'bilibili',
        mediaKind: 'video',
        resourceId: 'BV1xx411c7mD',
        partId: '12345',
      },
    })
    expect(media.type).toBe('remote-url')
    if (media.type === 'remote-url') {
      expect(media.url).toBe('http://127.0.0.1:8787/api/v1/media/grant-99')
      expect(media.requestHeaders).toBeUndefined()

      const mediaHttp = createBackendMediaHttpClient(() => client)
      const rangeResp = await mediaHttp.request({
        url: media.url,
        headers: { Range: 'bytes=0-3' },
        responseType: 'bytes',
      })
      expect(rangeResp.status).toBe(206)
      expect(rangeResp.body).toEqual(new Uint8Array([1, 2, 3, 4]))

      media.release?.()
      await vi.waitFor(() => {
        expect(requests.some((r) => r.method === 'DELETE' && r.url.endsWith('/grant-99'))).toBe(
          true,
        )
      })
    }
  })

  it('renders Desktop-aligned account settings panel, add/login overlay, and switch dialog', async () => {
    const transport: ServiceTransport = {
      async send(): Promise<ServiceTransportResponse> {
        return {
          status: 200,
          headers: { 'content-type': 'application/json' },
          text: JSON.stringify({
            accounts: [
              {
                id: 'bili-1',
                platformId: 'bilibili',
                name: '常用哔哩账号',
                platformUserId: '100',
                platformNickname: 'BiliTester',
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
      },
    }
    const client = createServiceApiClient({ baseUrl: 'http://127.0.0.1:8787/', transport })
    const runtime = new BackendAccountRuntime({ getClient: () => client })
    await runtime.refresh()

    const scope = effectScope()
    try {
      const settings = scope.run(() => useBackendAccountSettings(runtime))!
      const overviewHtml = await renderToString(
        createSSRApp({
          render: () => h(BackendAccountSettingsPanel, { settings, connected: true }),
        }),
      )
      expect(overviewHtml).toContain('平台账号')
      expect(overviewHtml).toContain('1 个账号 · 1 个已登录')
      expect(overviewHtml).toContain('一键检测')
      expect(overviewHtml).toContain('添加账号')

      settings.startAdd('bilibili', { standalone: true })
      settings.createName.value = '新增账号'
      const addHtml = await renderToString(
        createSSRApp({
          render: () => h(BackendAccountSettingsOverlay, { settings }),
        }),
      )
      expect(addHtml).toContain('aria-label="账号管理路径"')
      expect(addHtml).toContain('aria-label="选择平台"')
      expect(addHtml).toContain('value="新增账号"')
      expect(addHtml).toContain('添加并登录')

      const switchHtml = await renderToString(
        createSSRApp({
          render: () =>
            h(BackendAccountSwitchDialog, {
              platformId: 'bilibili',
              selectedId: 'bili-1',
              accounts: runtime.accounts.value,
            }),
        }),
      )
      expect(switchHtml).toContain('哔哩哔哩 · 切换账号')
      expect(switchHtml).toContain('BiliTester（常用哔哩账号）')
      expect(switchHtml).toContain('刷新状态')
      expect(switchHtml).toContain('管理账号')
    } finally {
      scope.stop()
    }
  })

  it('auto-discovers a shifted local backend port when 8787 is unavailable and ignores non-local targets', async () => {
    const probedUrls: string[] = []
    let activeLocalOrigin = 'http://127.0.0.1:8789'
    const transport: ServiceTransport = {
      async send(req): Promise<ServiceTransportResponse> {
        probedUrls.push(req.url)
        const parsed = new URL(req.url)
        if (parsed.origin === 'http://127.0.0.1:8788' && parsed.pathname === '/api/v1/health') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ status: 'ok', mode: 'remote-service', schemaVersion: 4 }),
          }
        }
        if (parsed.origin !== activeLocalOrigin) {
          throw new Error('ECONNREFUSED')
        }
        if (parsed.pathname === '/api/v1/health') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ status: 'ok', mode: 'local-service', schemaVersion: 4 }),
          }
        }
        if (parsed.pathname === '/api/v1/library') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json', etag: '"lib-1"' },
            text: JSON.stringify({
              schemaVersion: 4,
              revision: 1,
              profile: { id: 'web-local', displayName: 'Local' },
              settings: { historyLimit: 500 },
              tracks: [],
              playlists: [],
              history: [],
              customTracks: [],
            }),
          }
        }
        if (parsed.pathname === '/api/v1/namespaces/workbench') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ namespace: 'workbench', entries: [] }),
          }
        }
        if (parsed.pathname === '/api/v1/accounts') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ accounts: [] }),
          }
        }
        throw new Error(`Unexpected request: ${req.url}`)
      },
    }

    let saved: BackendConnectionConfig | undefined
    const session = createBackendSessionStore({
      defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
      autoDiscoverLocalPort: true,
      localPortFallbackSpan: 5,
      transport,
      configStorage: {
        read: () => saved,
        write: (config) => {
          saved = config
        },
      },
    })

    // 1. Default 8787 fails, 8788 is remote-service (must be ignored), 8789 local-service is discovered.
    expect(await session.connect()).toBe(true)
    expect(session.serverUrl.value).toBe('http://127.0.0.1:8789')
    expect(saved?.serverUrl).toBe('http://127.0.0.1:8789')

    // 2. When backend later moves back to 8787, reconnect discovers 8787 again.
    activeLocalOrigin = 'http://127.0.0.1:8787'
    expect(await session.connect()).toBe(true)
    expect(session.serverUrl.value).toBe('http://127.0.0.1:8787')
    expect(saved?.serverUrl).toBe('http://127.0.0.1:8787')

    // 3. Explicit custom URL must NOT probe the default loopback fallback window.
    probedUrls.length = 0
    expect(await session.connect({ serverUrl: 'http://127.0.0.1:9999' })).toBe(false)
    expect(probedUrls).toEqual(['http://127.0.0.1:9999/api/v1/health'])
    expect(saved).toEqual({ serverUrl: 'http://127.0.0.1:9999', mode: 'custom' })

    session.dispose()
  })

  it('persists explicit custom cloud endpoint immediately and preserves it across restarts when unreachable', async () => {
    const probedUrls: string[] = []
    let cloudOnline = false
    const transport: ServiceTransport = {
      async send(req): Promise<ServiceTransportResponse> {
        probedUrls.push(req.url)
        const parsed = new URL(req.url)
        if (!cloudOnline) {
          throw new AppError('network-error', 'ECONNREFUSED')
        }
        if (parsed.pathname === '/api/v1/health') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ status: 'ok', mode: 'remote-service', schemaVersion: 4 }),
          }
        }
        if (parsed.pathname === '/api/v1/library') {
          if (req.headers.Authorization !== 'Bearer cloud-token-1') {
            return { status: 401, headers: { 'content-type': 'application/json' }, text: '{}' }
          }
          return {
            status: 200,
            headers: { 'content-type': 'application/json', etag: '"lib-1"' },
            text: JSON.stringify({
              schemaVersion: 4,
              revision: 1,
              profile: { id: 'cloud-1', displayName: 'Cloud' },
              settings: { historyLimit: 500 },
              tracks: [],
              playlists: [],
              history: [],
              customTracks: [],
            }),
          }
        }
        if (parsed.pathname === '/api/v1/namespaces/workbench') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ namespace: 'workbench', entries: [] }),
          }
        }
        if (parsed.pathname === '/api/v1/accounts') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ accounts: [] }),
          }
        }
        throw new Error(`Unexpected request: ${req.url}`)
      },
    }

    let saved: BackendConnectionConfig | undefined
    const configStorage = {
      read: () => saved,
      write: (config: BackendConnectionConfig) => {
        saved = config
      },
    }

    const first = createBackendSessionStore({
      defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
      persistToken: true,
      autoDiscoverLocalPort: true,
      transport,
      configStorage,
    })
    expect(first.endpointMode.value).toBe('managed-local')

    // Explicit cloud config is persisted immediately even though the server is temporarily unreachable.
    expect(
      await first.connect({ serverUrl: 'https://cloud.example.com', token: 'cloud-token-1' }),
    ).toBe(false)
    expect(first.endpointMode.value).toBe('custom')
    expect(saved).toEqual({
      serverUrl: 'https://cloud.example.com',
      mode: 'custom',
      token: 'cloud-token-1',
    })
    expect(first.startupAlert.value).toMatchObject({
      reason: 'unreachable',
      targetUrl: 'https://cloud.example.com',
      endpointMode: 'custom',
    })
    expect(probedUrls).toEqual(['https://cloud.example.com/api/v1/health'])
    first.dispose()

    // Restarting with the same storage must NOT silently fall back to localhost.
    probedUrls.length = 0
    const restarted = createBackendSessionStore({
      defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
      persistToken: true,
      autoDiscoverLocalPort: true,
      transport,
      configStorage,
    })
    expect(restarted.serverUrl.value).toBe('https://cloud.example.com')
    expect(restarted.endpointMode.value).toBe('custom')
    expect(restarted.hasSavedToken.value).toBe(true)

    expect(await restarted.connect()).toBe(false)
    expect(probedUrls).toEqual(['https://cloud.example.com/api/v1/health'])
    expect(restarted.startupAlert.value?.reason).toBe('unreachable')
    expect(restarted.startupAlert.value?.targetUrl).toBe('https://cloud.example.com')

    // Once cloud recovers, startup reconnect succeeds with the preserved token and clears startupAlert.
    cloudOnline = true
    expect(await restarted.connect()).toBe(true)
    expect(restarted.startupAlert.value).toBeUndefined()
    restarted.dispose()
  })

  it('supports Web rememberToken opt-in/opt-out and renders toggle in BackendConnectionPanel', async () => {
    const authHeaders: Array<string | undefined> = []
    const transport: ServiceTransport = {
      async send(req): Promise<ServiceTransportResponse> {
        const parsed = new URL(req.url)
        if (parsed.pathname === '/api/v1/health') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ status: 'ok', mode: 'remote-service', schemaVersion: 4 }),
          }
        }
        if (parsed.pathname === '/api/v1/library') {
          authHeaders.push(req.headers.Authorization)
          if (req.headers.Authorization !== 'Bearer web-secret') {
            return { status: 401, headers: { 'content-type': 'application/json' }, text: '{}' }
          }
          return {
            status: 200,
            headers: { 'content-type': 'application/json', etag: '"lib-1"' },
            text: JSON.stringify({
              schemaVersion: 4,
              revision: 1,
              profile: { id: 'web-remote', displayName: 'Web Cloud' },
              settings: { historyLimit: 500 },
              tracks: [],
              playlists: [],
              history: [],
              customTracks: [],
            }),
          }
        }
        if (parsed.pathname === '/api/v1/namespaces/workbench') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ namespace: 'workbench', entries: [] }),
          }
        }
        if (parsed.pathname === '/api/v1/accounts') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ accounts: [] }),
          }
        }
        throw new Error(`Unexpected request: ${req.url}`)
      },
    }

    let saved: BackendConnectionConfig | undefined
    const configStorage = {
      read: () => saved,
      write: (config: BackendConnectionConfig) => {
        saved = config
      },
    }

    const webSession = createBackendSessionStore({
      defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
      persistToken: false,
      allowRememberTokenToggle: true,
      transport,
      configStorage,
    })

    // Default rememberToken is false: token works in memory but is NOT persisted.
    expect(webSession.rememberToken.value).toBe(false)
    expect(
      await webSession.connect({
        serverUrl: 'https://cloud.example.com',
        token: 'web-secret',
        rememberToken: false,
      }),
    ).toBe(true)
    expect(saved).toEqual({
      serverUrl: 'https://cloud.example.com',
      mode: 'custom',
      rememberToken: false,
    })
    expect(webSession.hasSavedToken.value).toBe(false)

    // Opting in persists token and shows saved-token hint in BackendConnectionPanel.
    expect(
      await webSession.connect({
        serverUrl: 'https://cloud.example.com',
        token: 'web-secret',
        rememberToken: true,
      }),
    ).toBe(true)
    expect(saved).toEqual({
      serverUrl: 'https://cloud.example.com',
      mode: 'custom',
      rememberToken: true,
      token: 'web-secret',
    })
    expect(webSession.hasSavedToken.value).toBe(true)

    const webPanelHtml = await renderToString(
      createSSRApp({
        render: () => h(BackendConnectionPanel, { session: webSession }),
      }),
    )
    expect(webPanelHtml).toContain('记住访问令牌')
    expect(webPanelHtml).toContain('已记住访问令牌')

    // Opting out removes persisted token immediately.
    webSession.setRememberToken(false)
    expect(saved).toEqual({
      serverUrl: 'https://cloud.example.com',
      mode: 'custom',
      rememberToken: false,
    })
    expect(webSession.hasSavedToken.value).toBe(false)

    // Switching to another origin must not reuse previous origin's in-memory token.
    expect(
      await webSession.connect({
        serverUrl: 'https://other.example.com',
        rememberToken: false,
      }),
    ).toBe(false)
    expect(webSession.startupAlert.value).toMatchObject({
      reason: 'auth-expired',
      targetUrl: 'https://other.example.com',
    })
    webSession.dispose()

    // Non-Web session without allowRememberTokenToggle hides the checkbox.
    const nativeSession = createBackendSessionStore({
      defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
      persistToken: true,
      transport,
    })
    const nativePanelHtml = await renderToString(
      createSSRApp({
        render: () => h(BackendConnectionPanel, { session: nativeSession }),
      }),
    )
    expect(nativePanelHtml).not.toContain('记住访问令牌')
    nativeSession.dispose()
    expect(authHeaders).toEqual(['Bearer web-secret', 'Bearer web-secret'])
  })

  it('classifies startup failures into structured startupAlert states with failing URL', async () => {
    const scenario = {
      mode: 'local-stopped' as
        | 'local-stopped'
        | 'unreachable'
        | 'auth-missing'
        | 'auth-401'
        | 'html-200'
        | 'http-404'
        | 'bad-health'
        | 'timeout',
    }

    const transport: ServiceTransport = {
      async send(req): Promise<ServiceTransportResponse> {
        const parsed = new URL(req.url)
        if (scenario.mode === 'local-stopped' || scenario.mode === 'unreachable') {
          throw new AppError('network-error', 'ECONNREFUSED')
        }
        if (scenario.mode === 'timeout') {
          throw new AppError('request-timeout', 'Timed out')
        }
        if (scenario.mode === 'html-200') {
          return {
            status: 200,
            headers: { 'content-type': 'text/html; charset=utf-8' },
            text: '<!doctype html><html><body>Not Any Music</body></html>',
          }
        }
        if (scenario.mode === 'http-404') {
          return {
            status: 404,
            headers: { 'content-type': 'text/plain' },
            text: 'Not Found',
          }
        }
        if (scenario.mode === 'bad-health') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ status: 'ok', service: 'unrelated' }),
          }
        }
        if (parsed.pathname === '/api/v1/health') {
          return {
            status: 200,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ status: 'ok', mode: 'remote-service', schemaVersion: 4 }),
          }
        }
        if (scenario.mode === 'auth-401' && parsed.pathname === '/api/v1/library') {
          return {
            status: 401,
            headers: { 'content-type': 'application/json' },
            text: JSON.stringify({ error: { code: 'not-authenticated', message: 'Invalid JWT' } }),
          }
        }
        throw new Error(`Unexpected request: ${req.url}`)
      },
    }

    const session = createBackendSessionStore({
      defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
      autoDiscoverLocalPort: false,
      transport,
    })

    // 1. Local backend stopped
    scenario.mode = 'local-stopped'
    expect(await session.connect()).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'local-backend-stopped',
      targetUrl: DEFAULT_LOCAL_BACKEND_URL,
      endpointMode: 'managed-local',
    })
    expect(session.startupAlert.value?.message).toContain(DEFAULT_LOCAL_BACKEND_URL)

    // 2. Remote endpoint unreachable
    scenario.mode = 'unreachable'
    expect(await session.connect({ serverUrl: 'https://down.example.com' })).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'unreachable',
      targetUrl: 'https://down.example.com',
      endpointMode: 'custom',
    })
    expect(session.startupAlert.value?.message).toContain('https://down.example.com')

    // 3. Remote endpoint missing token
    scenario.mode = 'auth-missing'
    expect(await session.connect({ serverUrl: 'https://auth.example.com' })).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'auth-expired',
      targetUrl: 'https://auth.example.com',
    })

    // 4. Remote endpoint 401 expired token
    scenario.mode = 'auth-401'
    expect(
      await session.connect({ serverUrl: 'https://auth.example.com', token: 'expired-token' }),
    ).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'auth-expired',
      targetUrl: 'https://auth.example.com',
    })
    expect(session.startupAlert.value?.message).toContain('401')

    // 5. Non-Any-Music endpoints (HTML 200, 404, invalid health schema, invalid URL syntax)
    scenario.mode = 'html-200'
    expect(await session.connect({ serverUrl: 'https://wrong.example.com' })).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'invalid-endpoint',
      targetUrl: 'https://wrong.example.com',
    })
    scenario.mode = 'http-404'
    expect(await session.connect({ serverUrl: 'https://wrong.example.com' })).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'invalid-endpoint',
      targetUrl: 'https://wrong.example.com',
    })
    scenario.mode = 'bad-health'
    expect(await session.connect({ serverUrl: 'https://wrong.example.com' })).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'invalid-endpoint',
      targetUrl: 'https://wrong.example.com',
    })
    expect(await session.connect({ serverUrl: 'not-a-url' })).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'invalid-endpoint',
      targetUrl: 'not-a-url',
    })

    // 6. Timeout
    scenario.mode = 'timeout'
    expect(await session.connect({ serverUrl: 'https://slow.example.com' })).toBe(false)
    expect(session.startupAlert.value).toMatchObject({
      reason: 'timeout',
      targetUrl: 'https://slow.example.com',
    })
    expect(session.startupAlert.value?.message).toContain('https://slow.example.com')

    // Dismiss clears startupAlert cleanly
    session.dismissStartupAlert()
    expect(session.startupAlert.value).toBeUndefined()

    session.dispose()
  })
})
