import MusicAppShell from '@any-music/ui/components/MusicAppShell.vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, inject, nextTick, reactive } from 'vue'

import { sidebarTransitionKey } from '../../src/composables/use-sidebar-grid-motion'
import type { SidebarTransitionState } from '../../src/composables/use-sidebar-grid-motion'
import { findCatalogElement, mountCatalogComponent } from './music-sources/catalog-test-renderer'

const cleanups: (() => void)[] = []

beforeEach(() => {
  vi.stubGlobal('window', { addEventListener: vi.fn(), removeEventListener: vi.fn() })
  vi.stubGlobal(
    'ShadowRoot',
    class {
      activeElement = null
    },
  )
})

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup()
  vi.unstubAllGlobals()
})

function mountShell(sidebarSide: 'left' | 'right') {
  const props = reactive({
    sidebarSide,
    sidebarCollapsed: false,
    mobileLayout: false,
    mobileDrawerOpen: false,
    hasPlayer: false,
    hasMobileNavigation: false,
  })
  let providedTransition: Readonly<{ value: SidebarTransitionState | undefined }> | undefined
  const probe = defineComponent({
    setup() {
      providedTransition = inject(sidebarTransitionKey, undefined)
      return () => h('div')
    },
  })
  const view = mountCatalogComponent(
    defineComponent({ setup: () => () => h(MusicAppShell, props, { default: () => h(probe) }) }),
    {},
  )
  cleanups.push(view.unmount)
  const shell = findCatalogElement(view.root, (node) => node.tag === 'section')
  const sidebar = findCatalogElement(view.root, (node) => node.tag === 'aside')
  const reducedMotion = { matches: false }
  const frames = new Map<number, FrameRequestCallback>()
  let frameId = 0
  const getAnimations = vi.fn<() => { transitionProperty: string; finished: Promise<void> }[]>(
    () => [],
  )
  Object.assign(shell, {
    getAnimations,
    ownerDocument: {
      defaultView: {
        matchMedia: () => reducedMotion,
        getComputedStyle: () => ({
          getPropertyValue: (name: string) =>
            name === '--am-size-sidebar-expanded'
              ? '248px'
              : name === '--am-size-sidebar-collapsed'
                ? '72px'
                : name === '--am-motion-normal'
                  ? '220ms'
                  : '',
        }),
        requestAnimationFrame(callback: FrameRequestCallback) {
          frames.set(++frameId, callback)
          return frameId
        },
        cancelAnimationFrame: (id: number) => frames.delete(id),
      },
    },
  })
  return {
    props,
    shell,
    sidebar,
    reducedMotion,
    getAnimations,
    isAnimated: () =>
      String(shell.props.class).includes('music-app-shell--mobile-drawer-transition'),
    isSidebarAnimated: () =>
      String(shell.props.class).includes('music-app-shell--sidebar-transition'),
    getSidebarTransition: () => providedTransition?.value,
    runAnimationFrames() {
      for (let frame = 0; frame < 2; frame++) {
        const callbacks = [...frames.values()]
        frames.clear()
        for (const callback of callbacks) callback(0)
      }
    },
    finishTransition: (propertyName = 'transform', target = sidebar) => {
      const handler = sidebar.props.onTransitionend as (event: unknown) => void
      handler({ propertyName, target, currentTarget: sidebar })
    },
  }
}

function createTransition(transitionProperty = 'grid-template-columns') {
  let finish!: () => void
  let cancel!: () => void
  const finished = new Promise<void>((resolve, reject) => {
    finish = resolve
    cancel = () => reject(new Error('Transition cancelled'))
  })
  return { transitionProperty, finished, finish, cancel }
}

describe('MusicAppShell responsive drawer motion', () => {
  it('releases the content when mobile layout ends before the drawer open prop clears', async () => {
    const view = mountShell('left')
    const content = findCatalogElement(view.shell, (node) => node.tag === 'main')
    const hasScrim = () =>
      view.shell.children.some((node) => node.props['aria-label'] === '关闭功能导航')

    view.props.mobileLayout = true
    view.props.mobileDrawerOpen = true
    await nextTick()
    expect(content.props.inert).toBe(true)
    expect(hasScrim()).toBe(true)

    view.props.mobileLayout = false
    await nextTick()
    expect(content.props.inert).toBeUndefined()
    expect(hasScrim()).toBe(false)
    expect(view.sidebar.props['aria-modal']).toBeUndefined()
    expect(view.isAnimated()).toBe(false)
  })

  it.each(['left', 'right'] as const)(
    'keeps the %s sidebar mounted and hides it without a transition on repeated breakpoint changes',
    async (side) => {
      const view = mountShell(side)
      expect(view.isAnimated()).toBe(false)
      expect(view.isSidebarAnimated()).toBe(false)
      view.props.sidebarCollapsed = true
      await nextTick()
      expect(view.isSidebarAnimated()).toBe(true)
      view.props.sidebarCollapsed = false
      await nextTick()
      expect(view.isSidebarAnimated()).toBe(true)
      view.props.sidebarSide = side === 'left' ? 'right' : 'left'
      await nextTick()
      expect(view.isSidebarAnimated()).toBe(false)
      view.props.sidebarCollapsed = true
      await nextTick()
      expect(view.isSidebarAnimated()).toBe(true)
      async function checkLayout(mobileLayout: boolean) {
        view.props.mobileLayout = mobileLayout
        await nextTick()
        expect(view.isAnimated()).toBe(false)
        expect(view.isSidebarAnimated()).toBe(false)
        expect(view.sidebar.props['aria-hidden']).toBe(mobileLayout ? 'true' : undefined)
        expect(view.sidebar.props.inert).toBe(mobileLayout ? true : undefined)
        expect(view.sidebar.parent).not.toBeNull()
      }
      await checkLayout(true)
      await checkLayout(false)
      await checkLayout(true)
    },
  )

  it('keeps the width stable through reversals until the current grid transition settles', async () => {
    const view = mountShell('left')
    const collapse = createTransition()
    const opacity = createTransition('opacity')
    view.getAnimations.mockReturnValue([opacity, collapse])
    view.props.sidebarCollapsed = true
    await nextTick()
    view.runAnimationFrames()

    const expand = createTransition()
    view.getAnimations.mockReturnValue([opacity, expand])
    view.props.sidebarCollapsed = false
    await nextTick()
    view.runAnimationFrames()

    opacity.finish()
    collapse.cancel()
    await Promise.resolve()
    await nextTick()
    expect(view.isSidebarAnimated()).toBe(true)

    expand.finish()
    await Promise.resolve()
    await nextTick()
    expect(view.isSidebarAnimated()).toBe(false)
  })

  it('clears the desktop transition when no grid animation starts or motion is reduced', async () => {
    const view = mountShell('right')
    view.props.sidebarCollapsed = true
    await nextTick()
    view.runAnimationFrames()
    await nextTick()
    expect(view.isSidebarAnimated()).toBe(false)

    view.reducedMotion.matches = true
    view.props.sidebarCollapsed = false
    await nextTick()
    expect(view.isSidebarAnimated()).toBe(false)
    expect(view.getAnimations).toHaveBeenCalledTimes(1)
  })

  it('starts desktop rail expansion immediately and publishes rail delta without a preparation stall', async () => {
    const view = mountShell('left')
    view.props.sidebarCollapsed = true
    await nextTick()
    view.runAnimationFrames()
    await nextTick()
    view.getAnimations.mockClear()

    const expand = createTransition()
    view.getAnimations.mockReturnValue([expand])
    view.props.sidebarCollapsed = false
    await nextTick()
    expect(view.isSidebarAnimated()).toBe(true)
    expect(view.getSidebarTransition()).toEqual({
      side: 'left',
      direction: 'expand',
      railDelta: 176,
    })

    view.runAnimationFrames()
    expect(view.getAnimations).toHaveBeenCalledTimes(1)
    expect(view.isSidebarAnimated()).toBe(true)

    expand.finish()
    await Promise.resolve()
    await nextTick()
    expect(view.isSidebarAnimated()).toBe(false)
    expect(view.getSidebarTransition()).toBeUndefined()
  })

  it('publishes proportional rail travel and duration on mid-flight reversals and clears them at settle', async () => {
    const view = mountShell('left')
    let sidebarWidth = 72
    Object.assign(view.sidebar, {
      getBoundingClientRect: () => ({ width: sidebarWidth }),
    })
    view.props.sidebarCollapsed = true
    await nextTick()
    view.runAnimationFrames()
    await nextTick()

    const expand = createTransition()
    view.getAnimations.mockReturnValue([expand])
    view.props.sidebarCollapsed = false
    await nextTick()
    // Full travel from rest omits inline travel/duration overrides so CSS defaults apply.
    expect(view.shell.props.style).toBeUndefined()

    // Reverse halfway through expansion (sidebar at 160px -> target 72px = 88px / 176px = 50%).
    sidebarWidth = 160
    const collapse = createTransition()
    view.getAnimations.mockReturnValue([collapse])
    view.props.sidebarCollapsed = true
    await nextTick()
    expect(view.shell.props.style).toEqual({
      '--am-shell-rail-travel': '88px',
      '--am-shell-rail-duration': '110ms',
    })

    view.runAnimationFrames()
    collapse.finish()
    await Promise.resolve()
    await nextTick()
    expect(view.isSidebarAnimated()).toBe(false)
    expect(view.shell.props.style).toBeUndefined()
  })

  it('animates mobile open/close, tolerates quick reversals and clears motion after its own slide', async () => {
    const view = mountShell('left')
    view.props.mobileLayout = true
    await nextTick()
    view.props.mobileDrawerOpen = true
    await nextTick()
    expect(view.isAnimated()).toBe(true)
    expect(view.sidebar.props.role).toBe('dialog')

    view.finishTransition('opacity')
    view.finishTransition('transform', view.sidebar.parent!)
    await nextTick()
    expect(view.isAnimated()).toBe(true)

    view.props.mobileDrawerOpen = false
    await nextTick()
    expect(view.isAnimated()).toBe(true)
    expect(view.sidebar.props.inert).toBe(true)
    view.props.mobileDrawerOpen = true
    await nextTick()
    expect(view.isAnimated()).toBe(true)
    view.finishTransition()
    await nextTick()
    expect(view.isAnimated()).toBe(false)

    view.props.mobileDrawerOpen = false
    await nextTick()
    expect(view.isAnimated()).toBe(true)
    view.finishTransition()
    await nextTick()
    expect(view.isAnimated()).toBe(false)
  })

  it('cancels drawer motion when changing side or leaving mobile even while closing', async () => {
    const view = mountShell('left')
    view.props.mobileLayout = true
    view.props.mobileDrawerOpen = true
    await nextTick()
    expect(view.isAnimated()).toBe(false)
    view.props.sidebarSide = 'right'
    view.props.mobileDrawerOpen = false
    await nextTick()
    expect(view.isAnimated()).toBe(false)

    view.props.mobileDrawerOpen = true
    await nextTick()
    expect(view.isAnimated()).toBe(true)
    view.props.mobileDrawerOpen = false
    await nextTick()
    expect(view.isAnimated()).toBe(true)
    view.props.mobileLayout = false
    await nextTick()
    expect(view.isAnimated()).toBe(false)
    view.props.mobileLayout = true
    await nextTick()
    expect(view.isAnimated()).toBe(false)
  })
})
