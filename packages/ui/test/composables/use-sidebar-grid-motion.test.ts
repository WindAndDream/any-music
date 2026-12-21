import { describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick, provide, shallowRef } from 'vue'

import {
  sidebarTransitionKey,
  useSidebarGridMotion,
} from '../../src/composables/use-sidebar-grid-motion'
import type { SidebarTransitionState } from '../../src/composables/use-sidebar-grid-motion'
import { mountCatalogComponent } from '../components/music-sources/catalog-test-renderer'
import { createResizeEnvironment } from '../fixtures/virtual-scroll/resize-observer'

function box(left: number, top: number, width: number, height: number) {
  return { left, top, width, height, right: left + width, bottom: top + height }
}

interface MountGridOptions {
  hasKeyedColumnMotion?: boolean
  initialWide?: boolean
  initialColumns?: number
  side?: 'left' | 'right'
}

function mountGrid(options: MountGridOptions = {}) {
  const {
    hasKeyedColumnMotion = false,
    initialWide = false,
    initialColumns = 2,
    side = 'left',
  } = options
  const env = createResizeEnvironment()
  const transition = shallowRef<SidebarTransitionState>()
  let isWide = initialWide
  let currentColumns = initialColumns
  let gridLeft = initialWide ? (side === 'left' ? 20 : 20) : side === 'left' ? 80 : 20
  let railDuration = ''
  const style = {
    direction: 'ltr',
    getPropertyValue: (name: string) => {
      if (name === '--am-shell-rail-duration') return railDuration
      if (name === '--am-motion-normal') return '220ms'
      if (name === '--am-ease-emphasized') return 'ease-in-out'
      return ''
    },
  }
  const getComputedStyle = vi.fn(() => style)
  Object.assign(env.view, { getComputedStyle })
  const gridWidth = () => (isWide ? 270 : 210)
  const gridBox = () => box(gridLeft, 0, gridWidth(), 4000)
  const grid = {
    ownerDocument: env.document,
    isConnected: true,
    hasAttribute: () => false,
    getBoundingClientRect: vi.fn(gridBox),
  } as unknown as HTMLElement
  const records = Array.from({ length: 100 }, (_, index) => {
    const animation = Object.assign(new EventTarget(), {
      cancel: vi.fn(),
    })
    const markers = new Map<string, string>()
    let overrideRect: ReturnType<typeof box> | undefined
    return {
      animation,
      markers,
      isConnected: true,
      parentElement: grid,
      setOverrideRect(rect: ReturnType<typeof box> | undefined) {
        overrideRect = rect
      },
      getBoundingClientRect: vi.fn(() => {
        if (overrideRect) return overrideRect
        const trackWidth = (gridWidth() - (currentColumns - 1) * 10) / currentColumns
        return box(
          gridLeft + (index % currentColumns) * (trackWidth + 10),
          Math.floor(index / currentColumns) * 80,
          trackWidth,
          80,
        )
      }),
      getAttribute: (name: string) => markers.get(name) ?? null,
      hasAttribute: (name: string) => markers.has(name),
      setAttribute: (name: string, value: string) => markers.set(name, value),
      removeAttribute: (name: string) => markers.delete(name),
      animate: vi.fn(() => animation),
    }
  })
  Object.assign(grid, { children: records })
  const viewport = {
    getBoundingClientRect: () => box(20, 80, 270, 80),
  } as HTMLElement
  const feature = defineComponent({
    setup() {
      useSidebarGridMotion({
        element: grid,
        scrollElement: viewport,
        hasKeyedColumnMotion,
      })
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
    records,
    getComputedStyle,
    dispose: view.unmount,
    setRailDuration(value: string) {
      railDuration = value
    },
    setLayout(next: { wide: boolean; columns: number; left: number }) {
      isWide = next.wide
      currentColumns = next.columns
      gridLeft = next.left
      env.observers.at(-1)?.notify([grid])
    },
  }
}

describe('bidirectional sidebar grid motion', () => {
  it('animates visible cards with translate + scale on collapse without walking offscreen cells', () => {
    const grid = mountGrid({ initialWide: false, initialColumns: 2, side: 'left' })
    try {
      grid.transition.value = { side: 'left', direction: 'collapse', railDelta: 60 }
      // Collapse widens the grid at t=0 while its rail-adjacent left edge starts at 80px.
      grid.setLayout({ wide: true, columns: 2, left: 80 })
      expect(grid.records.filter(({ animate }) => animate.mock.calls.length)).toEqual(
        grid.records.slice(2, 4),
      )
      expect(grid.records[2]!.animate).toHaveBeenCalledWith(
        [
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: `${100 / 130} 1`,
          },
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: '1 1',
          },
        ],
        { duration: 220, easing: 'ease-in-out' },
      )
      expect(grid.records[3]!.animate).toHaveBeenCalledWith(
        [
          {
            transformOrigin: '0 0',
            translate: '-30px 0px',
            scale: `${100 / 130} 1`,
          },
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: '1 1',
          },
        ],
        { duration: 220, easing: 'ease-in-out' },
      )
      expect(grid.records[3]!.markers.has('data-am-grid-moving')).toBe(true)
      grid.transition.value = undefined
      expect(grid.records[3]!.animation.cancel).toHaveBeenCalledOnce()
      expect(grid.records[3]!.markers.has('data-am-grid-moving')).toBe(false)
    } finally {
      grid.dispose()
    }
  })

  it.each([
    ['left', 80, '-60px 0px', '-30px 0px'],
    ['right', 20, '0px 0px', '30px 0px'],
  ] as const)(
    'flips visible cards directly into final narrow bounds on %s-rail expand so settle has zero snap',
    (side, narrowLeft, firstTranslate, secondTranslate) => {
      const grid = mountGrid({ initialWide: true, initialColumns: 2, side })
      try {
        grid.transition.value = { side, direction: 'expand', railDelta: 60 }
        // Expand padding-box immediately narrows the grid into its final narrow coordinates.
        grid.setLayout({ wide: false, columns: 2, left: narrowLeft })
        expect(grid.records.filter(({ animate }) => animate.mock.calls.length)).toEqual(
          grid.records.slice(2, 4),
        )
        expect(grid.records[2]!.animate).toHaveBeenCalledWith(
          [
            {
              transformOrigin: '0 0',
              translate: firstTranslate,
              scale: `${130 / 100} 1`,
            },
            {
              transformOrigin: '0 0',
              translate: '0px 0px',
              scale: '1 1',
            },
          ],
          { duration: 220, easing: 'ease-in-out' },
        )
        expect(grid.records[3]!.animate).toHaveBeenCalledWith(
          [
            {
              transformOrigin: '0 0',
              translate: secondTranslate,
              scale: `${130 / 100} 1`,
            },
            {
              transformOrigin: '0 0',
              translate: '0px 0px',
              scale: '1 1',
            },
          ],
          { duration: 220, easing: 'ease-in-out' },
        )
        grid.transition.value = undefined
        expect(grid.records[2]!.markers.has('data-am-grid-moving')).toBe(false)
      } finally {
        grid.dispose()
      }
    },
  )

  it('waits for Vue patch on virtual grids and animates column-count drops on expand without a late snap', async () => {
    const grid = mountGrid({
      hasKeyedColumnMotion: true,
      initialWide: true,
      initialColumns: 3,
      side: 'left',
    })
    try {
      grid.transition.value = { side: 'left', direction: 'expand', railDelta: 60 }
      grid.setLayout({ wide: false, columns: 2, left: 80 })
      // Virtual grid waits for nextTick so Vue commits updated gridRowStart/gridColumnStart first.
      expect(grid.records[3]!.animate).not.toHaveBeenCalled()
      await nextTick()
      // Cell 3 (index 3) moved from row 1 col 0 (left=20, top=80, w=83.33) to row 1 col 1 (left=190, top=80, w=100).
      expect(grid.records[3]!.animate).toHaveBeenCalledWith(
        [
          {
            transformOrigin: '0 0',
            translate: '-170px 0px',
            scale: `${(270 - 20) / 3 / 100} 1`,
          },
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: '1 1',
          },
        ],
        { duration: 220, easing: 'ease-in-out' },
      )
      // Cell 4 (index 4) moved across rows from row 1 col 1 (top=80) to row 2 col 0 (top=160).
      expect(grid.records[4]!.animate).toHaveBeenCalledWith(
        [
          {
            transformOrigin: '0 0',
            translate: `${20 + ((270 - 20) / 3 + 10) - 80}px -80px`,
            scale: `${(270 - 20) / 3 / 100} 1`,
          },
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: '1 1',
          },
        ],
        { duration: 220, easing: 'ease-in-out' },
      )
    } finally {
      grid.dispose()
    }
  })

  it('continues smoothly from live painted bounds during a mid-flight expand -> collapse reversal', () => {
    const grid = mountGrid({ initialWide: true, initialColumns: 2, side: 'left' })
    try {
      grid.transition.value = { side: 'left', direction: 'expand', railDelta: 60 }
      grid.setLayout({ wide: false, columns: 2, left: 80 })
      expect(grid.records[2]!.animate).toHaveBeenCalledTimes(1)
      expect(grid.records[2]!.markers.has('data-am-grid-moving')).toBe(true)

      // Simulate mid-flight interpolated on-screen rect halfway through expand.
      grid.records[2]!.setOverrideRect(box(50, 80, 115, 80))
      grid.records[3]!.setOverrideRect(box(175, 80, 115, 80))

      // Reverse back to collapse while expand animation is still active with shortened duration.
      grid.setRailDuration('110ms')
      grid.transition.value = { side: 'left', direction: 'collapse', railDelta: 60 }
      expect(grid.records[2]!.animation.cancel).toHaveBeenCalledTimes(1)
      expect(grid.records[2]!.markers.has('data-am-grid-moving')).toBe(true)

      // Clear live override and apply wide layout for collapse.
      grid.records[2]!.setOverrideRect(undefined)
      grid.records[3]!.setOverrideRect(undefined)
      grid.setLayout({ wide: true, columns: 2, left: 50 })

      expect(grid.records[2]!.animate).toHaveBeenCalledTimes(2)
      expect(grid.records[2]!.animate).toHaveBeenLastCalledWith(
        [
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: `${115 / 130} 1`,
          },
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: '1 1',
          },
        ],
        { duration: 110, easing: 'ease-in-out' },
      )
      expect(grid.records[3]!.animate).toHaveBeenLastCalledWith(
        [
          {
            transformOrigin: '0 0',
            translate: '-15px 0px',
            scale: `${115 / 130} 1`,
          },
          {
            transformOrigin: '0 0',
            translate: '0px 0px',
            scale: '1 1',
          },
        ],
        { duration: 110, easing: 'ease-in-out' },
      )
    } finally {
      grid.dispose()
    }
  })

  it('skips when a cell is already owned by an unrelated moving or landing animation', () => {
    const grid = mountGrid({ initialWide: true, initialColumns: 2, side: 'left' })
    try {
      grid.records[2]!.setAttribute('data-am-grid-landing', '')
      grid.transition.value = { side: 'left', direction: 'expand', railDelta: 60 }
      grid.setLayout({ wide: false, columns: 2, left: 80 })
      expect(grid.records.every(({ animate }) => !animate.mock.calls.length)).toBe(true)
    } finally {
      grid.dispose()
    }
  })

  it('animates the inner .virtual-grid-cell__flip surface on virtual cells while retaining data-am-grid-moving on the outer cell', async () => {
    const grid = mountGrid({
      hasKeyedColumnMotion: true,
      initialWide: false,
      initialColumns: 2,
      side: 'left',
    })
    try {
      const flipSurface = {
        animate: vi.fn(() => Object.assign(new EventTarget(), { cancel: vi.fn() })),
        getBoundingClientRect: vi.fn(() => grid.records[2]!.getBoundingClientRect()),
      } as unknown as HTMLElement
      Object.assign(grid.records[2]!, {
        querySelector: (selector: string) =>
          selector === '.virtual-grid-cell__flip' ? flipSurface : null,
      })
      grid.transition.value = { side: 'left', direction: 'collapse', railDelta: 60 }
      grid.setLayout({ wide: true, columns: 2, left: 80 })
      await nextTick()
      expect(grid.records[2]!.animate).not.toHaveBeenCalled()
      expect(flipSurface.animate).toHaveBeenCalledOnce()
      expect(grid.records[2]!.markers.has('data-am-grid-moving')).toBe(true)
      grid.transition.value = undefined
      expect(grid.records[2]!.markers.has('data-am-grid-moving')).toBe(false)
    } finally {
      grid.dispose()
    }
  })
})
