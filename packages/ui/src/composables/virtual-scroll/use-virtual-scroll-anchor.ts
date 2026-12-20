import { computed, nextTick, onScopeDispose, readonly, shallowRef, toValue, watch } from 'vue'
import type { MaybeRefOrGetter } from 'vue'

import { retainNativeScrollAnchor as suppressNativeAnchor } from '../native-scroll-anchor'
import type { useVirtualScrollContext } from './use-virtual-scroll-context'
import type { VirtualItemKey } from './virtual-row-geometry'

export interface VirtualScrollAnchorItem {
  key: VirtualItemKey
  index: number
  /** List-local coordinates, without preceding headers. */
  start: number
  end: number
  size: number
}

/** Immutable layout snapshot. Lookups must not scan the complete collection during scrolling. */
export interface VirtualScrollAnchorGeometry {
  count: number
  totalSize: number
  getItem: (index: number) => VirtualScrollAnchorItem | undefined
  indexOf: (key: VirtualItemKey) => number | undefined
  findItemAtOffset: (offset: number) => VirtualScrollAnchorItem | undefined
}

export interface VirtualScrollAnchorOptions {
  context: Pick<
    ReturnType<typeof useVirtualScrollContext>,
    'metrics' | 'scrollElement' | 'refresh'
  > & {
    syncScrollOffset?: () => void
  }
  geometry: MaybeRefOrGetter<VirtualScrollAnchorGeometry>
  enabled?: MaybeRefOrGetter<boolean>
  /** Advance for intentional scroll resets/navigation, together with the new collection. */
  resetKey?: MaybeRefOrGetter<unknown>
}

export interface VirtualScrollAnchor {
  key: VirtualItemKey
  index: number
  /** Offset of the viewport start inside this occurrence, including a following row gap. */
  offset: number
}

interface CapturedAnchor {
  root: HTMLElement
  scrollOffset: number
  candidates: readonly VirtualScrollAnchor[]
}

function isScrollKey(event: Event) {
  const key = (event as KeyboardEvent).key
  return ['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' '].includes(key)
}

/**
 * Opt-in semantic compensation for an existing vertical scroll root. Changes coalesce after
 * Vue renders; input, actual scrolling, reset and presentation replacement always win.
 * Layout/collection snapshots are caller-owned, and nothing enters product persistence.
 */
export function useVirtualScrollAnchor(options: VirtualScrollAnchorOptions) {
  const anchor = shallowRef<VirtualScrollAnchor | undefined>()
  const pending = shallowRef(false)
  const pendingCapture = shallowRef<CapturedAnchor | undefined>()
  const pendingTicket = shallowRef(0)
  let baseline: CapturedAnchor | undefined
  let generation = 0
  let disposed = false
  let writing = false
  let suspended = false
  let suspensionLeases = 0
  let suspensionGeneration = 0

  function resolveOffset(
    captured: CapturedAnchor,
    geometry: VirtualScrollAnchorGeometry,
    listOffset: number,
  ): number | undefined {
    let target: { item: VirtualScrollAnchorItem; offset: number } | undefined
    for (const candidate of captured.candidates) {
      const index = geometry.indexOf(candidate.key)
      const item = index === undefined ? undefined : geometry.getItem(index)
      if (item) {
        target = { item, offset: candidate.offset }
        break
      }
    }
    // If the occurrence and its immediate neighbors disappeared together, retain the
    // nearest logical position. The fallback is bounded and deterministic, not a scan.
    if (!target && geometry.count) {
      const original = captured.candidates[0]!
      const item = geometry.getItem(Math.min(original.index, geometry.count - 1))
      if (item) target = { item, offset: original.offset }
    }
    const offset = target ? Math.max(0, listOffset + target.item.start + target.offset) : undefined
    return offset !== undefined && Number.isFinite(offset) ? offset : undefined
  }

  const pendingScrollOffset = computed(() => {
    const captured = pendingCapture.value
    if (!captured) return undefined
    const root = options.context.scrollElement.value
    const metrics = options.context.metrics.value
    if (!root || root !== captured.root || !metrics.ready || !(toValue(options.enabled) ?? true))
      return undefined
    return resolveOffset(captured, toValue(options.geometry), metrics.listOffset)
  })

  function cancelPending() {
    generation++
    pending.value = false
    pendingCapture.value = undefined
  }

  function captureFrom(
    geometry: VirtualScrollAnchorGeometry,
    root: HTMLElement,
    origin: number,
    scrollOffset = root.scrollTop,
  ): CapturedAnchor | undefined {
    const localOffset = scrollOffset - origin
    // Before/after this surface, preserve the caller's surrounding content instead of
    // inventing an anchor in a list that does not contain the viewport's leading edge.
    if (!geometry.count || localOffset < 0 || localOffset >= geometry.totalSize) return
    const item = geometry.findItemAtOffset(localOffset)
    if (!item) return
    const candidates = [item, geometry.getItem(item.index + 1), geometry.getItem(item.index - 1)]
      .filter((candidate): candidate is VirtualScrollAnchorItem => candidate !== undefined)
      .map((candidate) => ({
        key: candidate.key,
        index: candidate.index,
        offset: localOffset - candidate.start,
      }))
    return { root, scrollOffset, candidates }
  }

  function capture(useMetricsScroll = false) {
    const metrics = options.context.metrics.value
    const root = options.context.scrollElement.value
    baseline =
      root && metrics.ready && (toValue(options.enabled) ?? true)
        ? captureFrom(
            toValue(options.geometry),
            root,
            metrics.listOffset,
            useMetricsScroll ? metrics.scrollOffset : root.scrollTop,
          )
        : undefined
    anchor.value = baseline?.candidates[0]
  }

  function cancel(useMetricsScroll = false) {
    cancelPending()
    capture(useMetricsScroll)
  }

  /** Deliberate multi-render navigation owns scroll until its bounded handoff completes. */
  function suspend() {
    cancelPending()
    suspensionLeases++
    capture()
    let held = true
    return () => {
      if (!held) return
      held = false
      suspensionLeases--
      if (!disposed && !suspensionLeases) capture()
    }
  }

  function suspendThroughRender(useMetricsScroll = false) {
    cancel(useMetricsScroll)
    suspended = true
    const ticket = ++suspensionGeneration
    void nextTick(() => {
      if (disposed || ticket !== suspensionGeneration) return
      suspended = false
      capture(useMetricsScroll)
    })
  }

  // Ensure a post-flush tick exists whenever compensation is queued so nextTick runs after
  // all same-tick post watchers (including context hide/root replacement) complete.
  watch(pendingTicket, () => {}, { flush: 'post' })

  function schedule() {
    if (pending.value || !baseline || suspensionLeases) return
    const captured = baseline
    const ticket = ++generation
    pending.value = true
    pendingCapture.value = captured
    pendingTicket.value = ticket
    void nextTick(() => {
      if (disposed || ticket !== generation) return
      const offset = pendingScrollOffset.value
      const root = options.context.scrollElement.value
      const metrics = options.context.metrics.value
      if (
        !root ||
        root !== captured.root ||
        !metrics.ready ||
        !(toValue(options.enabled) ?? true)
      ) {
        pending.value = false
        pendingCapture.value = undefined
        capture()
        return
      }
      if (offset === undefined || offset === captured.scrollOffset) {
        // The anchored item did not move. Skip forcing a synchronous layout read of scrollTop.
        pending.value = false
        pendingCapture.value = undefined
        capture(true)
        return
      }
      // Covers scrollbar/programmatic/native adjustments that precede their scroll event.
      // When shrinking extent causes the browser to clamp scrollTop to maxScroll, continue
      // compensating instead of mistaking browser clamping for a user scroll.
      const currentScrollTop = root.scrollTop
      if (currentScrollTop !== captured.scrollOffset) {
        const maxScroll =
          Number.isFinite(root.scrollHeight) && Number.isFinite(root.clientHeight)
            ? Math.max(0, root.scrollHeight - root.clientHeight)
            : undefined
        const browserClamped =
          maxScroll !== undefined &&
          captured.scrollOffset > maxScroll &&
          Math.abs(currentScrollTop - maxScroll) <= 1
        if (!browserClamped) {
          pending.value = false
          pendingCapture.value = undefined
          capture()
          return
        }
      }
      writing = true
      try {
        if (currentScrollTop !== offset) root.scrollTop = offset
        // Sync metrics.scrollOffset before paint so virtualized views never paint a blank frame
        // while waiting for the asynchronous DOM scroll event.
        options.context.syncScrollOffset?.()
      } finally {
        writing = false
        pending.value = false
        pendingCapture.value = undefined
      }
      capture()
    })
  }

  watch(
    [
      () => options.context.scrollElement.value,
      () => options.context.metrics.value.ready,
      () => toValue(options.enabled) ?? true,
    ],
    ([root, ready, enabled], previous, onCleanup) => {
      // A newly shown/replaced root owns its current position. Geometry can publish later
      // in the same render; do not reuse a pre-replacement coordinate system for that work.
      if (previous.length) suspendThroughRender()
      else cancel()
      if (!root || !ready || !enabled) return
      const restoreNativeAnchor = suppressNativeAnchor(root)
      const handleInput = (event: Event) => {
        if (event.type !== 'keydown' || isScrollKey(event)) suspendThroughRender()
      }
      const events = ['wheel', 'touchstart', 'touchmove', 'pointerdown', 'keydown']
      for (const event of events) root.addEventListener(event, handleInput, { passive: true })
      onCleanup(() => {
        for (const event of events) root.removeEventListener(event, handleInput)
        restoreNativeAnchor()
        cancelPending()
        baseline = undefined
        anchor.value = undefined
      })
    },
    { immediate: true, flush: 'sync' },
  )

  watch(
    [() => toValue(options.geometry), () => options.context.metrics.value.listOffset],
    () => {
      if (suspended || suspensionLeases || !baseline) capture(suspended)
      else schedule()
    },
    { flush: 'sync' },
  )
  watch(
    () => options.context.metrics.value.scrollOffset,
    () => {
      if (writing) capture()
      else suspendThroughRender(true)
    },
    { flush: 'sync' },
  )
  watch(
    () => toValue(options.resetKey),
    () => suspendThroughRender(false),
    { flush: 'sync' },
  )
  onScopeDispose(() => {
    disposed = true
    cancelPending()
    baseline = undefined
    anchor.value = undefined
  })

  // An explicit recapture supersedes earlier compensation just like cancellation; callers
  // must not receive an old queued write after choosing a new semantic baseline.
  const reset = () => cancel(false)
  return {
    anchor: readonly(anchor),
    pending: readonly(pending),
    pendingScrollOffset,
    capture: reset,
    cancel: reset,
    suspend,
  }
}
