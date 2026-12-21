import { inject, onScopeDispose, toValue, watch } from 'vue'
import type { MaybeRefOrGetter } from 'vue'

import { isFocusUnavailable } from './focus-availability'
import { sidebarTransitionKey } from './use-sidebar-grid-motion'
import { observeVirtualElement } from './virtual-scroll/virtual-scroll-resize-observer'

export interface SidebarSurfaceMotionOptions {
  /** Layout container observed for width changes; receives `data-am-sidebar-motion` while active. */
  container: MaybeRefOrGetter<HTMLElement | null>
  /** Visual panel frame animated with GPU-composited translate + scale. */
  backdrop?: MaybeRefOrGetter<HTMLElement | null>
  /** Inner copy/controls animated with pure GPU-composited translate so text never distorts. */
  content?: MaybeRefOrGetter<HTMLElement | null>
}

interface RectSnapshot {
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

function snapshotRect(element: HTMLElement | null | undefined): RectSnapshot | undefined {
  if (!element?.isConnected) return undefined
  const rect = element.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return undefined
  return { left: rect.left, top: rect.top, width: rect.width, height: rect.height }
}

/**
 * Synchronize a single surface panel (such as an empty-state card) and its centered copy with
 * desktop sidebar expand, collapse, and mid-flight reversals using GPU-composited FLIP.
 */
export function useSidebarSurfaceMotion(options: SidebarSurfaceMotionOptions): void {
  const sidebarTransition = inject(sidebarTransitionKey, undefined)
  if (!sidebarTransition) return

  let activeContainer: HTMLElement | undefined
  let activeAnimations: Animation[] = []
  let stopObserver: (() => void) | undefined
  let generation = 0

  function clearObserver() {
    stopObserver?.()
    stopObserver = undefined
  }

  function cancelAnimations(releaseMarker: boolean) {
    const running = activeAnimations
    activeAnimations = []
    for (const animation of running) {
      animation.cancel()
    }
    if (releaseMarker) {
      activeContainer?.removeAttribute('data-am-sidebar-motion')
      activeContainer = undefined
    }
  }

  watch(
    [sidebarTransition, () => toValue(options.container)],
    ([transition, container]) => {
      const currentGeneration = ++generation
      clearObserver()

      if (
        !transition ||
        !container?.isConnected ||
        isFocusUnavailable(container) ||
        !container.closest('.music-app-shell__content')
      ) {
        cancelAnimations(true)
        return
      }

      const view = container.ownerDocument.defaultView
      if (!view) {
        cancelAnimations(true)
        return
      }

      const beforeWidth = container.getBoundingClientRect().width
      if (beforeWidth <= 0) {
        cancelAnimations(true)
        return
      }

      const backdrop = toValue(options.backdrop)
      const content = toValue(options.content)
      // Capture live painted bounds before cancelling prior animations so mid-flight reversals
      // continue smoothly from the exact current on-screen position and size.
      const beforeBackdrop = snapshotRect(backdrop)
      const beforeContent = snapshotRect(content)
      if (!beforeBackdrop && !beforeContent) {
        cancelAnimations(true)
        return
      }

      if (activeContainer && activeContainer !== container) {
        activeContainer.removeAttribute('data-am-sidebar-motion')
      }
      activeContainer = container
      cancelAnimations(false)

      const expectWider = transition.direction === 'collapse'
      stopObserver = observeVirtualElement(container, ([entry]) => {
        if (currentGeneration !== generation || !entry || !container.isConnected) return
        const afterWidth = container.getBoundingClientRect().width
        const matched = expectWider
          ? afterWidth > beforeWidth + 0.5
          : afterWidth < beforeWidth - 0.5
        if (!matched) return
        clearObserver()

        const style = view.getComputedStyle(container)
        const duration = readDurationMs(style)
        const easing = style.getPropertyValue('--am-ease-emphasized').trim() || 'ease'
        const launched: Animation[] = []

        if (backdrop?.isConnected && beforeBackdrop && typeof backdrop.animate === 'function') {
          const afterBackdrop = snapshotRect(backdrop)
          if (afterBackdrop) {
            const dx = beforeBackdrop.left - afterBackdrop.left
            const dy = beforeBackdrop.top - afterBackdrop.top
            const rawSx = beforeBackdrop.width / afterBackdrop.width
            const rawSy = beforeBackdrop.height / afterBackdrop.height
            const sx = Math.abs(rawSx - 1) <= 0.002 ? 1 : rawSx
            const sy = Math.abs(rawSy - 1) <= 0.002 ? 1 : rawSy
            if (
              Math.abs(dx) > 0.5 ||
              Math.abs(dy) > 0.5 ||
              Math.abs(sx - 1) > 0.002 ||
              Math.abs(sy - 1) > 0.002
            ) {
              container.setAttribute('data-am-sidebar-motion', '')
              launched.push(
                backdrop.animate(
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
                ),
              )
            }
          }
        }

        if (content?.isConnected && beforeContent && typeof content.animate === 'function') {
          const afterContent = snapshotRect(content)
          if (afterContent) {
            const dx =
              beforeContent.left +
              beforeContent.width / 2 -
              (afterContent.left + afterContent.width / 2)
            const dy =
              beforeContent.top +
              beforeContent.height / 2 -
              (afterContent.top + afterContent.height / 2)
            if (Math.abs(dx) > 0.5 || Math.abs(dy) > 0.5) {
              launched.push(
                content.animate([{ translate: `${dx}px ${dy}px` }, { translate: '0px 0px' }], {
                  duration,
                  easing,
                }),
              )
            }
          }
        }

        if (!launched.length) {
          cancelAnimations(true)
          return
        }

        activeAnimations = launched
        let remaining = launched.length
        const settle = () => {
          if (currentGeneration !== generation) return
          remaining--
          if (remaining <= 0) {
            activeAnimations = []
            container.removeAttribute('data-am-sidebar-motion')
            if (activeContainer === container) activeContainer = undefined
          }
        }
        for (const animation of launched) {
          animation.addEventListener('finish', settle, { once: true })
          animation.addEventListener('cancel', settle, { once: true })
        }
      })
    },
    { flush: 'sync' },
  )

  onScopeDispose(() => {
    generation++
    clearObserver()
    cancelAnimations(true)
  })
}
