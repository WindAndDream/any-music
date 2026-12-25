import { describe, expect, it, vi } from 'vitest'
import { defineComponent, h, provide, shallowRef } from 'vue'

import { sidebarTransitionKey } from '../../src/composables/use-sidebar-grid-motion'
import type { SidebarTransitionState } from '../../src/composables/use-sidebar-grid-motion'
import { useSidebarSurfaceMotion } from '../../src/composables/use-sidebar-surface-motion'
import { mountCatalogComponent } from '../components/music-sources/catalog-test-renderer'
import { createResizeEnvironment } from '../fixtures/virtual-scroll/resize-observer'

function box(left: number, top: number, width: number, height: number) {
  return { left, top, width, height, right: left + width, bottom: top + height }
}

function mountSurface(options: { insideContent?: boolean; initialWide?: boolean } = {}) {
  const { insideContent = true, initialWide = true } = options
  const env = createResizeEnvironment()
  const transition = shallowRef<SidebarTransitionState>()
  let isWide = initialWide
  let railDuration = ''
  const style = {
    getPropertyValue: (name: string) => {
      if (name === '--am-shell-rail-duration') return railDuration
      if (name === '--am-motion-normal') return '220ms'
      if (name === '--am-ease-emphasized') return 'ease-in-out'
      return ''
    },
  }
  Object.assign(env.view, { getComputedStyle: vi.fn(() => style) })

  const markers = new Map<string, string>()
  let containerLeft = initialWide ? 100 : 276
  const containerWidth = () => (isWide ? 1140 : 964)
  let backdropOverride: ReturnType<typeof box> | undefined
  let contentOverride: ReturnType<typeof box> | undefined

  const backdropAnimation = Object.assign(new EventTarget(), { cancel: vi.fn() })
  const contentAnimation = Object.assign(new EventTarget(), { cancel: vi.fn() })

  const container = {
    ownerDocument: env.document,
    isConnected: true,
    closest: (selector: string) =>
      insideContent && selector === '.music-app-shell__content' ? ({} as HTMLElement) : null,
    getBoundingClientRect: vi.fn(() => box(containerLeft, 100, containerWidth(), 400)),
    getAttribute: (name: string) => markers.get(name) ?? null,
    hasAttribute: (name: string) => markers.has(name),
    setAttribute: (name: string, value: string) => markers.set(name, value),
    removeAttribute: (name: string) => markers.delete(name),
  } as unknown as HTMLElement

  const backdrop = {
    isConnected: true,
    getBoundingClientRect: vi.fn(
      () => backdropOverride ?? box(containerLeft, 100, containerWidth(), 400),
    ),
    animate: vi.fn(() => backdropAnimation),
  } as unknown as HTMLElement

  const content = {
    isConnected: true,
    getBoundingClientRect: vi.fn(() => {
      if (contentOverride) return contentOverride
      const center = containerLeft + containerWidth() / 2
      return box(center - 120, 260, 240, 80)
    }),
    animate: vi.fn(() => contentAnimation),
  } as unknown as HTMLElement

  const feature = defineComponent({
    setup() {
      useSidebarSurfaceMotion({ container, backdrop, content })
      return () => h('div')
    },
  })
  const view = mountCatalogComponent(
    defineComponent({
      setup() {
        provide(sidebarTransitionKey, transition)
        return () => h(feature)
      },
    }),
    {},
  )

  return {
    transition,
    markers,
    backdrop,
    content,
    backdropAnimation,
    contentAnimation,
    dispose: view.unmount,
    setRailDuration(value: string) {
      railDuration = value
    },
    setOverrides(next: { backdrop?: ReturnType<typeof box>; content?: ReturnType<typeof box> }) {
      backdropOverride = next.backdrop
      contentOverride = next.content
    },
    setLayout(next: { wide: boolean; left: number }) {
      isWide = next.wide
      containerLeft = next.left
      env.observers.at(-1)?.notify([container])
    },
  }
}

describe('useSidebarSurfaceMotion', () => {
  it('animates the backdrop frame with scale and centered copy with pure translate on expand', () => {
    const surface = mountSurface({ initialWide: true })
    try {
      surface.transition.value = { side: 'left', direction: 'expand', railDelta: 176 }
      surface.setLayout({ wide: false, left: 276 })

      expect(surface.markers.has('data-am-sidebar-motion')).toBe(true)
      expect(surface.backdrop.animate).toHaveBeenCalledWith(
        [
          {
            transformOrigin: '0 0',
            translate: '-176px 0px',
            scale: `${1140 / 964} 1`,
          },
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: '1 1',
          },
        ],
        { duration: 220, easing: 'ease-in-out' },
      )
      expect(surface.content.animate).toHaveBeenCalledWith(
        [{ translate: '-88px 0px' }, { translate: '0px 0px' }],
        { duration: 220, easing: 'ease-in-out' },
      )

      surface.backdropAnimation.dispatchEvent(new Event('finish'))
      expect(surface.markers.has('data-am-sidebar-motion')).toBe(true)
      surface.contentAnimation.dispatchEvent(new Event('finish'))
      expect(surface.markers.has('data-am-sidebar-motion')).toBe(false)
    } finally {
      surface.dispose()
    }
  })

  it('continues smoothly from live painted bounds on mid-flight reversals', () => {
    const surface = mountSurface({ initialWide: true })
    try {
      surface.transition.value = { side: 'left', direction: 'expand', railDelta: 176 }
      surface.setLayout({ wide: false, left: 276 })

      surface.setOverrides({
        backdrop: box(188, 100, 1052, 400),
        content: box(188 + 1052 / 2 - 120, 260, 240, 80),
      })
      surface.setRailDuration('110ms')
      surface.transition.value = { side: 'left', direction: 'collapse', railDelta: 176 }
      expect(surface.backdropAnimation.cancel).toHaveBeenCalledOnce()
      expect(surface.contentAnimation.cancel).toHaveBeenCalledOnce()

      surface.setOverrides({})
      surface.setLayout({ wide: true, left: 100 })
      expect(surface.backdrop.animate).toHaveBeenLastCalledWith(
        [
          {
            transformOrigin: '0 0',
            translate: '88px 0px',
            scale: `${1052 / 1140} 1`,
          },
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: '1 1',
          },
        ],
        { duration: 110, easing: 'ease-in-out' },
      )
      expect(surface.content.animate).toHaveBeenLastCalledWith(
        [{ translate: '44px 0px' }, { translate: '0px 0px' }],
        { duration: 110, easing: 'ease-in-out' },
      )
    } finally {
      surface.dispose()
    }
  })

  it('skips empty states rendered outside the workspace content region', () => {
    const surface = mountSurface({ insideContent: false, initialWide: true })
    try {
      surface.transition.value = { side: 'left', direction: 'expand', railDelta: 176 }
      surface.setLayout({ wide: false, left: 276 })
      expect(surface.backdrop.animate).not.toHaveBeenCalled()
      expect(surface.content.animate).not.toHaveBeenCalled()
      expect(surface.markers.has('data-am-sidebar-motion')).toBe(false)
    } finally {
      surface.dispose()
    }
  })
})
