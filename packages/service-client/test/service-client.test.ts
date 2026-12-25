import { describe, expect, it, vi } from 'vitest'
import { createSSRApp, effectScope, h } from 'vue'
import { renderToString } from 'vue/server-renderer'

import {
  BackendAccountRuntime,
  createBackendMediaHttpClient,
  createBackendMusicSources,
  createServiceApiClient,
  type ServiceTransport,
  type ServiceTransportResponse,
} from '../src/index'
import {
  BackendAccountSettingsOverlay,
  BackendAccountSettingsPanel,
  BackendAccountSwitchDialog,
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
})
