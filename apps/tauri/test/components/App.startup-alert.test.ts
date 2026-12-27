import { toAppErrorState } from '@any-music/core'
import type { BackendStartupAlert } from '@any-music/service-client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick, shallowRef } from 'vue'

import App from '@/App.vue'

import { TestNode, nodes, renderer } from '../fixtures/node-renderer'

const state = vi.hoisted(() => ({
  openSettings: vi.fn(),
  refreshSession: vi.fn().mockResolvedValue(undefined),
  connect: vi.fn<() => Promise<boolean>>().mockResolvedValue(false),
  isConnected: null as ReturnType<typeof shallowRef<boolean>> | null,
  busy: null as ReturnType<typeof shallowRef<boolean>> | null,
  syncErrorMessage: null as ReturnType<typeof shallowRef<string>> | null,
  startupAlert: null as ReturnType<typeof shallowRef<BackendStartupAlert | undefined>> | null,
  overlayTarget: null as TestNode | null,
}))

vi.mock('vue', async (load) => {
  const vue = await load<typeof import('vue')>()
  return {
    ...vue,
    Transition: vue.defineComponent({
      inheritAttrs: false,
      setup:
        (_, { slots }) =>
        () =>
          slots.default?.(),
    }),
  }
})

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue(undefined) }))
vi.mock('@/platform/configure-tauri-workbench', async () => {
  const { shallowRef: makeShallowRef } = await import('vue')
  const { AccountRuntime } = await import('@/features/accounts/account-runtime')
  const isConnected = makeShallowRef(false)
  const busy = makeShallowRef(false)
  const syncErrorMessage = makeShallowRef('无法连接后端服务。')
  const startupAlert = makeShallowRef<BackendStartupAlert | undefined>(undefined)
  state.isConnected = isConnected
  state.busy = busy
  state.syncErrorMessage = syncErrorMessage
  state.startupAlert = startupAlert
  return {
    accountRuntime: new AccountRuntime(),
    tauriBackendSession: {
      isConnected,
      busy,
      syncErrorMessage,
      startupAlert,
      networkSummary: makeShallowRef('后端服务连接异常'),
      connect: state.connect,
      dismissStartupAlert: () => {
        startupAlert.value = undefined
      },
      accountRuntime: {
        accounts: makeShallowRef([]),
        selectedAccountIds: makeShallowRef({}),
        getTrackAccountName: () => undefined,
        getSelectedAccountName: () => undefined,
        selectAccount: vi.fn(),
      },
    },
    getNativeRuntimeCapabilities: () => ({
      platform: 'windows',
      form: 'desktop',
      accountTransport: 'provided',
    }),
  }
})
vi.mock('@any-music/music-workbench/components/music-sources/MusicSourceWorkbench.vue', () => ({
  default: defineComponent({
    setup(_, { expose, slots }) {
      const openSettings = (section?: string | null) => {
        state.openSettings(section)
      }
      expose({ openSettings, refreshSession: state.refreshSession })
      return () =>
        h('main', [
          slots['account-overlays']?.({
            refreshSession: state.refreshSession,
            openSettings,
            isMobileLayout: false,
            overlayTarget: state.overlayTarget,
            suspended: false,
          }),
        ])
    },
  }),
}))

const cleanups: (() => void)[] = []

function makeCloudAlert(): BackendStartupAlert {
  return {
    reason: 'unreachable',
    targetUrl: 'https://cloud.example.com',
    endpointMode: 'custom',
    title: '后端接口不可达',
    message: '无法连接后端接口 https://cloud.example.com，请检查网络、服务状态或地址配置。',
    error: toAppErrorState(new Error('Failed to fetch'), 'network-error'),
  }
}

beforeEach(() => {
  vi.stubGlobal('window', new EventTarget())
  vi.stubGlobal('document', { removeEventListener: vi.fn() })
  state.openSettings.mockClear()
  state.refreshSession.mockClear()
  state.connect.mockClear()
  if (state.isConnected) state.isConnected.value = false
  if (state.busy) state.busy.value = false
  if (state.syncErrorMessage) state.syncErrorMessage.value = '无法连接后端服务。'
  if (state.startupAlert) state.startupAlert.value = makeCloudAlert()
})

afterEach(() => {
  cleanups.splice(0).forEach((cleanup) => cleanup())
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

function mount() {
  const root = new TestNode('root')
  state.overlayTarget = root
  const app = renderer.createApp(App)
  app.mount(root)
  cleanups.push(() => app.unmount())

  async function click(label: string) {
    const button = nodes(root).find(
      (node) => node.tag === 'button' && node.textContent.trim() === label,
    )
    expect(button, label).toBeDefined()
    ;(button!.props.onClick as () => void)()
    await nextTick()
  }

  return { root, click }
}

describe('Tauri App backend startup failure alert', () => {
  it('shows top startup alert for failing endpoint and wires retry, settings, and dismiss', async () => {
    const { root, click } = mount()
    await nextTick()

    expect(root.textContent).toContain('后端接口不可达')
    expect(root.textContent).toContain('https://cloud.example.com')
    expect(nodes(root).some((node) => node.props.class === 'app-toast__message')).toBe(false)

    // Clicking retry triggers tauriBackendSession.connect()
    await click('重试')
    expect(state.connect).toHaveBeenCalledTimes(1)

    // Clicking settings dismisses the top alert and opens the 'proxy' backend settings section
    await click('修改接口')
    expect(state.openSettings).toHaveBeenCalledWith('proxy')
    expect(state.startupAlert!.value).toBeUndefined()
    expect(nodes(root).some((node) => node.props.class === 'backend-startup-alert__card')).toBe(
      false,
    )
    expect(nodes(root).some((node) => node.props.class === 'app-toast__message')).toBe(false)

    // Re-show alert and verify Dismiss clears it cleanly
    state.startupAlert!.value = makeCloudAlert()
    await nextTick()
    expect(nodes(root).some((node) => node.props.class === 'backend-startup-alert__card')).toBe(
      true,
    )
    await click('关闭')
    expect(state.startupAlert!.value).toBeUndefined()
    expect(nodes(root).some((node) => node.props.class === 'backend-startup-alert__card')).toBe(
      false,
    )
    expect(nodes(root).some((node) => node.props.class === 'app-toast__message')).toBe(false)
  })

  it('auto-dismisses connected backend sync error toasts (e.g. AM-1001) and pauses while hovered', async () => {
    vi.useFakeTimers()
    try {
      state.isConnected!.value = true
      state.startupAlert!.value = undefined
      state.syncErrorMessage!.value = ''

      const { root } = mount()
      await nextTick()
      expect(nodes(root).some((node) => node.props.class === 'app-toast__message')).toBe(false)

      state.syncErrorMessage!.value = '曲目来源标识无效。（错误码：AM-1001）'
      await nextTick()

      const toast = nodes(root).find(
        (node) =>
          node.props.role === 'alert' &&
          node.textContent.includes('曲目来源标识无效。（错误码：AM-1001）'),
      )
      expect(toast).toBeDefined()

      vi.advanceTimersByTime(4000)
      await nextTick()
      ;(toast!.props.onMouseenter as () => void)()
      vi.advanceTimersByTime(10_000)
      await nextTick()
      expect(root.textContent).toContain('曲目来源标识无效。（错误码：AM-1001）')

      ;(toast!.props.onMouseleave as () => void)()
      vi.advanceTimersByTime(1000)
      await nextTick()
      expect(root.textContent).not.toContain('曲目来源标识无效。（错误码：AM-1001）')
      expect(nodes(root).some((node) => node.props.class === 'app-toast__message')).toBe(false)
    } finally {
      vi.useRealTimers()
    }
  })
})
