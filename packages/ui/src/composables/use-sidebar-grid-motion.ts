import { inject, nextTick, onScopeDispose, toValue, watch } from 'vue'
import type { InjectionKey, MaybeRefOrGetter, Ref } from 'vue'

import { isFocusUnavailable } from './focus-availability'
import { createGridMoveAnimations } from './grid-move-animations'
import { observeVirtualElement } from './virtual-scroll/virtual-scroll-resize-observer'

export interface SidebarTransitionState {
  side: 'left' | 'right'
  direction: 'collapse' | 'expand'
  railDelta?: number
}

export const sidebarTransitionKey: InjectionKey<Readonly<Ref<SidebarTransitionState | undefined>>> =
  Symbol('sidebar transition')

export interface SidebarGridMotionOptions {
  element: MaybeRefOrGetter<HTMLElement | null>
  scrollElement?: MaybeRefOrGetter<HTMLElement | null>
  getLayout?: () => { width: number; columns: number; columnGap: number }
  /** Virtual grids patch cell placement in Vue's microtask flush after ResizeObserver updates. */
  hasKeyedColumnMotion?: boolean
}

interface CellRectSnapshot {
  left: number
  top: number
  width: number
  height: number
}

function readDurationMs(style: CSSStyleDeclaration): number {
  const token =
    style.getPropertyValue('--am-shell-rail-duration').trim() ||
    style.getPropertyValue('--am-motion-normal').trim()
  const duration = Number.parseFloat(token) * (token.endsWith('ms') ? 1 : 1000)
  return Number.isFinite(duration) && duration > 0 ? duration : 220
}

/** Animate the inner FLIP surface on virtual cells so natural measurement wrappers stay untransformed. */
function getMotionSurface(cell: HTMLElement): HTMLElement {
  return cell.querySelector?.<HTMLElement>('.virtual-grid-cell__flip') ?? cell
}

function findVisibleCells(grid: HTMLElement, viewportBounds: DOMRect) {
  const cells = grid.children
  // Rows follow DOM order. Find the visible range without walking offscreen cells.
  let start = 0
  let end = cells.length
  while (start < end) {
    const middle = Math.floor((start + end) / 2)
    if (cells[middle]!.getBoundingClientRect().bottom <= viewportBounds.top) start = middle + 1
    else end = middle
  }
  const visible: { cell: HTMLElement; rect: DOMRect }[] = []
  for (let index = start; index < cells.length; index++) {
    const cell = cells[index] as HTMLElement
    const rect = cell.getBoundingClientRect()
    if (rect.top >= viewportBounds.bottom) break
    visible.push({ cell, rect })
  }
  return visible
}

/**
 * Synchronize visible grid cards with desktop sidebar expand, collapse and mid-flight reversals.
 * Both directions commit their final content width once at transition start and FLIP visible
 * cards with GPU-composited translate + scale, so settle requires zero reflow and zero snap.
 */
export function useSidebarGridMotion(options: SidebarGridMotionOptions) {
  const sidebarTransition = inject(sidebarTransitionKey, undefined)
  if (!sidebarTransition) return

  const animations = createGridMoveAnimations()
  const ownedCells = new Set<HTMLElement>()
  let stopObserver: (() => void) | undefined
  let generation = 0

  function clearObserver() {
    stopObserver?.()
    stopObserver = undefined
  }

  function clearOwnedAnimations() {
    animations.cancel()
    ownedCells.clear()
  }

  watch(
    [sidebarTransition, () => toValue(options.element)],
    ([transition, grid]) => {
      const currentGeneration = ++generation
      clearObserver()

      if (!transition || !grid?.isConnected || isFocusUnavailable(grid)) {
        clearOwnedAnimations()
        return
      }

      const view = grid.ownerDocument.defaultView
      if (!view) {
        clearOwnedAnimations()
        return
      }
      const viewport =
        toValue(options.scrollElement) ??
        grid.closest<HTMLElement>('[data-am-scroll-key="workspace"]')
      if (!viewport || grid.hasAttribute('data-am-grid-dragging')) {
        clearOwnedAnimations()
        return
      }

      const beforeWidth = options.getLayout?.().width || grid.getBoundingClientRect().width
      if (beforeWidth <= 0) {
        clearOwnedAnimations()
        return
      }

      // Capture live on-screen bounds before cancelling any in-flight sidebar animation, so
      // mid-flight reversals continue smoothly from the exact painted coordinates.
      const viewportBounds = viewport.getBoundingClientRect()
      const visible = findVisibleCells(grid, viewportBounds)
      const beforeRects = new Map<HTMLElement, CellRectSnapshot>()
      for (const { cell, rect } of visible) {
        if (
          cell.hasAttribute('data-am-grid-landing') ||
          (cell.hasAttribute('data-am-grid-moving') && !ownedCells.has(cell))
        ) {
          clearOwnedAnimations()
          return
        }
        const surface = getMotionSurface(cell)
        const painted = surface === cell ? rect : surface.getBoundingClientRect()
        beforeRects.set(cell, {
          left: painted.left,
          top: painted.top,
          width: painted.width,
          height: painted.height,
        })
      }

      // Keep visibility leases across cancellation and the single layout patch, then rebase.
      animations.interrupt()
      for (const cell of beforeRects.keys()) {
        animations.retain(cell)
        ownedCells.add(cell)
      }
      animations.prune(new Set(beforeRects.keys()))
      for (const cell of ownedCells) {
        if (!beforeRects.has(cell)) ownedCells.delete(cell)
      }
      if (!beforeRects.size) {
        clearOwnedAnimations()
        return
      }

      const expectWider = transition.direction === 'collapse'
      const runFlip = () => {
        if (
          currentGeneration !== generation ||
          !grid.isConnected ||
          grid.hasAttribute('data-am-grid-dragging')
        ) {
          clearOwnedAnimations()
          return
        }
        const style = view.getComputedStyle(grid)
        const duration = readDurationMs(style)
        const easing = style.getPropertyValue('--am-ease-emphasized').trim() || 'ease'
        const moves: {
          cell: HTMLElement
          surface: HTMLElement
          dx: number
          dy: number
          sx: number
          sy: number
        }[] = []

        for (const [cell, before] of beforeRects) {
          const surface = getMotionSurface(cell)
          if (
            !cell.isConnected ||
            cell.parentElement !== grid ||
            typeof surface.animate !== 'function' ||
            cell.hasAttribute('data-am-grid-landing')
          )
            continue
          const after = surface.getBoundingClientRect()
          if (after.width <= 0 || after.height <= 0) continue
          const dx = before.left - after.left
          const dy = before.top - after.top
          const rawSx = before.width / after.width
          const rawSy = before.height / after.height
          const sx = Math.abs(rawSx - 1) <= 0.002 ? 1 : rawSx
          const sy = Math.abs(rawSy - 1) <= 0.002 ? 1 : rawSy
          if (
            Math.abs(dx) > 0.5 ||
            Math.abs(dy) > 0.5 ||
            Math.abs(sx - 1) > 0.002 ||
            Math.abs(sy - 1) > 0.002
          ) {
            moves.push({ cell, surface, dx, dy, sx, sy })
          }
        }

        const movingSet = new Set(moves.map(({ cell }) => cell))
        animations.prune(movingSet)
        for (const cell of ownedCells) {
          if (!movingSet.has(cell)) ownedCells.delete(cell)
        }
        if (!moves.length) return

        for (const { cell, surface, dx, dy, sx, sy } of moves) {
          animations.animate(
            cell,
            surface,
            [
              {
                transformOrigin: '0 0',
                translate: `${dx}px ${dy}px`,
                scale: `${sx} ${sy}`,
              },
              {
                transformOrigin: '0 0',
                translate: '0px 0px',
                scale: '1 1',
              },
            ],
            { duration, easing },
          )
        }
      }

      stopObserver = observeVirtualElement(grid, ([entry]) => {
        if (!entry || !grid.isConnected || grid.hasAttribute('data-am-grid-dragging')) return
        const afterWidth = grid.getBoundingClientRect().width
        const matched = expectWider
          ? afterWidth > beforeWidth + 0.5
          : afterWidth < beforeWidth - 0.5
        if (!matched) return
        clearObserver()
        if (options.hasKeyedColumnMotion) {
          // VirtualTrackCardGrid commits updated gridRowStart/gridColumnStart and scroll-anchor
          // adjustments in Vue's microtask flush before browser paint.
          void nextTick(runFlip)
        } else {
          runFlip()
        }
      })
    },
    { flush: 'sync' },
  )

  onScopeDispose(() => {
    generation++
    clearObserver()
    clearOwnedAnimations()
  })
}
