import { AppError } from '@any-music/core'
import {
  createBackendSessionStore,
  DEFAULT_LOCAL_BACKEND_URL,
  type ServiceTransport,
  type ServiceTransportResponse,
} from '@any-music/service-client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createRenderer, defineComponent, h, nextTick } from 'vue'

import App from '@/App.vue'

class TestNode {
  parent: TestNode | null = null
  children: TestNode[] = []
  props: Record<string, unknown> = {}
  text = ''
  readonly tag: string
  constructor(tag: string) {
    this.tag = tag
  }
  get textContent(): string {
    return this.text + this.children.map((child) => child.textContent).join('')
  }
}

function collectNodes(root: TestNode): TestNode[] {
  return [root, ...root.children.flatMap(collectNodes)]
}

const renderer = createRenderer<TestNode, TestNode>({
  createElement: (tag) => new TestNode(tag),
  createText: (text) => Object.assign(new TestNode('#text'), { text }),
  createComment: () => new TestNode('#comment'),
  setText: (node, text) => {
    node.text = text
  },
  setElementText: (node, text) => {
    node.text = text
    node.children = []
  },
  parentNode: (node) => node.parent,
  nextSibling: (node) => node.parent?.children[node.parent.children.indexOf(node) + 1] ?? null,
  patchProp: (node, key, _prev, value) => {
    node.props[key] = value
  },
  insert(node, parent, anchor) {
    if (node.parent) node.parent.children = node.parent.children.filter((child) => child !== node)
    node.parent = parent
    const index = anchor ? parent.children.indexOf(anchor) : -1
    if (index < 0) parent.children.push(node)
    else parent.children.splice(index, 0, node)
  },
  remove(node) {
    if (node.parent) node.parent.children = node.parent.children.filter((child) => child !== node)
    node.parent = null
  },
})

const workbench = vi.hoisted(() => ({
  openSettings: vi.fn(),
  refreshSession: vi.fn().mockResolvedValue(undefined),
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

vi.mock('@any-music/music-workbench/components/music-sources/MusicSourceWorkbench.vue', () => ({
  default: defineComponent({
    setup(_, { expose, slots }) {
      const openSettings = (section?: string | null) => {
        workbench.openSettings(section)
      }
      expose({ openSettings, refreshSession: workbench.refreshSession })
      return () =>
        h('main', [
          slots['account-overlays']?.({
            refreshSession: workbench.refreshSession,
            openSettings,
            isMobileLayout: false,
            overlayTarget: workbench.overlayTarget,
            suspended: false,
          }),
        ])
    },
  }),
}))

const cleanups: (() => void)[] = []

beforeEach(() => {
  vi.stubGlobal('window', new EventTarget())
  workbench.openSettings.mockClear()
  workbench.refreshSession.mockClear()
})

afterEach(() => {
  cleanups.splice(0).forEach((cleanup) => cleanup())
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('Userscript App startup failure alert', () => {
  it('renders top startup alert with failing URL and wires retry, settings, and dismiss actions', async () => {
    let attempts = 0
    const transport: ServiceTransport = {
      async send(): Promise<ServiceTransportResponse> {
        attempts += 1
        throw new AppError('network-error', 'Connection refused')
      },
    }
    const session = createBackendSessionStore({
      defaultServerUrl: DEFAULT_LOCAL_BACKEND_URL,
      autoDiscoverLocalPort: false,
      transport,
    })
    cleanups.push(() => session.dispose())

    expect(await session.connect()).toBe(false)
    expect(attempts).toBe(1)

    const root = new TestNode('root')
    workbench.overlayTarget = root
    const app = renderer.createApp(App, { session })
    app.mount(root)
    cleanups.push(() => app.unmount())
    await nextTick()

    const findButton = (label: string) =>
      collectNodes(root).find((node) => node.tag === 'button' && node.textContent.trim() === label)

    expect(root.textContent).toContain('本机后端服务未启动')
    expect(root.textContent).toContain(DEFAULT_LOCAL_BACKEND_URL)
    expect(collectNodes(root).some((node) => node.props.class === 'app-toast__message')).toBe(false)

    // Retry re-invokes session.connect()
    const retryBtn = findButton('重试')
    expect(retryBtn).toBeDefined()
    ;(retryBtn!.props.onClick as () => void)()
    await vi.waitFor(() => {
      expect(attempts).toBe(2)
      expect(session.startupAlert.value?.reason).toBe('local-backend-stopped')
    })
    await nextTick()

    // Backend settings button dismisses top alert and opens 'proxy' settings
    const settingsBtn = findButton('修改接口')
    expect(settingsBtn).toBeDefined()
    ;(settingsBtn!.props.onClick as () => void)()
    await nextTick()
    expect(workbench.openSettings).toHaveBeenCalledWith('proxy')
    expect(session.startupAlert.value).toBeUndefined()
    expect(collectNodes(root).some((node) => node.props.class === 'app-toast__message')).toBe(false)

    // Re-trigger failure and verify Dismiss clears top alert without showing fallback AppToast
    expect(await session.connect()).toBe(false)
    await nextTick()
    const dismissBtn = findButton('关闭')
    expect(dismissBtn).toBeDefined()
    ;(dismissBtn!.props.onClick as () => void)()
    await nextTick()
    expect(session.startupAlert.value).toBeUndefined()
    expect(
      collectNodes(root).some((node) => node.props.class === 'backend-startup-alert__card'),
    ).toBe(false)
    expect(collectNodes(root).some((node) => node.props.class === 'app-toast__message')).toBe(false)
  })
})
