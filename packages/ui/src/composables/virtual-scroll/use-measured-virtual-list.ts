import { computed, toValue } from 'vue'
import type { MaybeRefOrGetter } from 'vue'

import type { FixedVirtualListItem, FixedVirtualListOptions } from './use-fixed-virtual-list'
import { useVirtualItemMeasurements } from './use-virtual-item-measurements'
import type { VirtualItemGeneration } from './use-virtual-item-measurements'
import { useVirtualScrollContext } from './use-virtual-scroll-context'
import { createVirtualListGeometry } from './virtual-list-geometry'
import { createVirtualRetainedRange } from './virtual-retained-range'
import { createVirtualItemIndex, createVirtualRowGeometry } from './virtual-row-geometry'

export interface MeasuredVirtualListOptions<T> extends Omit<
  FixedVirtualListOptions<T>,
  'itemSize'
> {
  /** Positive fallback for unmeasured/evicted occurrences; never applied as a CSS height. */
  estimatedItemSize: MaybeRefOrGetter<number>
  layoutGeneration?: MaybeRefOrGetter<VirtualItemGeneration>
  /** Caller-owned semantic revision, including offscreen title/tag/expansion edits. */
  getContentGeneration: (item: T, index: number) => VirtualItemGeneration
  cacheLimit?: number
}

function nonnegative(value: number, name: string) {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(`Invalid ${name}`)
  return value
}

/** Vertical measured foundation. Native markup and natural measurement units remain caller-owned. */
export function useMeasuredVirtualList<T>(options: MeasuredVirtualListOptions<T>) {
  const source = computed(() => toValue(options.items))
  const index = computed(() => createVirtualItemIndex(source.value, options.getItemKey))
  const count = computed(() => source.value.length)
  const estimatedItemSize = computed(() => {
    const size = nonnegative(toValue(options.estimatedItemSize), 'estimated item size')
    if (!size) throw new RangeError('Invalid estimated item size')
    return size
  })
  const gap = computed(() => nonnegative(toValue(options.gap) ?? 0, 'item gap'))
  const paddingStart = computed(() =>
    nonnegative(toValue(options.paddingStart) ?? 0, 'start padding'),
  )
  const paddingEnd = computed(() => nonnegative(toValue(options.paddingEnd) ?? 0, 'end padding'))
  const overscan = computed(() => {
    const value = toValue(options.overscan) ?? 2
    if (!Number.isSafeInteger(value) || value < 0) throw new RangeError('Invalid overscan')
    return value
  })
  const context = useVirtualScrollContext(options)
  const measurements = useVirtualItemMeasurements({
    context,
    layoutGeneration: options.layoutGeneration,
    cacheLimit: options.cacheLimit,
    getContentGeneration: (key) => {
      const position = index.value.indexOf(key)
      return position === undefined
        ? undefined
        : options.getContentGeneration(source.value[position]!, position)
    },
  })
  const measuredSizes = computed(() => {
    const identity = index.value
    const estimate = estimatedItemSize.value
    const sizes = new Map<number, number>()
    for (const [key, height] of measurements.heights.value) {
      const position = identity.indexOf(key)
      if (position !== undefined && height !== estimate) sizes.set(position, height)
    }
    return sizes
  })
  const rows = computed(() =>
    createVirtualRowGeometry({
      count: count.value,
      columns: 1,
      rowGap: gap.value,
      paddingStart: paddingStart.value,
      paddingEnd: paddingEnd.value,
      defaultRowSize: estimatedItemSize.value,
      rowSizes: measuredSizes.value,
    }),
  )
  const totalSize = computed(() => rows.value.totalSize)
  const ready = computed(() => context.metrics.value.ready)
  const geometry = computed(() => createVirtualListGeometry(index.value, rows.value))
  const rangeExtractor = computed(() =>
    createVirtualRetainedRange(toValue(options.retainedIndexes) ?? [], count.value),
  )
  const listOffset = computed(() => context.metrics.value.listOffset)
  // Resolve visible rows directly from sparse O(log deviations) geometry; bounded cache
  // remains the sole height authority with no O(N) rebuilds on natural-height commits.
  const virtualItems = computed<readonly FixedVirtualListItem<T>[]>(() => {
    const overscanItems = overscan.value
    const snapshot = rows.value
    if (!ready.value || !snapshot.rowCount) return []
    const viewportHeight = context.metrics.value.viewportHeight
    if (viewportHeight <= 0) return []
    const localStart = context.metrics.value.scrollOffset - listOffset.value
    const startRow = snapshot.findRowAtOffset(localStart)
    if (!startRow) return []
    const lastIndex = snapshot.rowCount - 1
    let endIndex = startRow.index
    const limit = localStart + viewportHeight
    while (endIndex < lastIndex && snapshot.getRow(endIndex)!.end < limit) endIndex++
    const indexes = rangeExtractor.value({
      startIndex: startRow.index,
      endIndex,
      overscan: overscanItems,
      count: snapshot.rowCount,
    })
    const keys = index.value.keys
    const items = source.value
    return indexes.flatMap((position) => {
      const row = snapshot.getRow(position)
      if (!row) return []
      return [
        {
          key: keys[position]!,
          index: position,
          item: items[position]!,
          start: row.start,
          end: row.end,
          size: row.size,
        },
      ]
    })
  })
  return { context, count, totalSize, virtualItems, measurements, geometry }
}
