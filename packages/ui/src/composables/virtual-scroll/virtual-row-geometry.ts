export type VirtualItemKey = string | number

/** Build once per real collection change; scroll/drag lookup never rescans the source array. */
export function createVirtualItemIndex<T>(
  items: readonly T[],
  getKey: (item: T, index: number) => VirtualItemKey,
) {
  const indexes = new Map<VirtualItemKey, number>()
  const keys = items.map((item, index) => {
    const key = getKey(item, index)
    if (typeof key === 'number' && !Number.isFinite(key))
      throw new TypeError('Virtual item keys must be finite')
    if (indexes.has(key)) throw new TypeError(`Duplicate virtual item key: ${key}`)
    indexes.set(key, index)
    return key
  })
  return { keys: Object.freeze(keys), indexOf: (key: VirtualItemKey) => indexes.get(key) }
}

export interface VirtualLogicalRow {
  index: number
  startIndex: number
  /** Exclusive, including the final partial row. */
  endIndex: number
  start: number
  end: number
  size: number
}
export interface VirtualRowGeometryOptions {
  count: number
  columns: number
  rowGap?: number
  listOffset?: number
  paddingStart?: number
  paddingEnd?: number
  /** Highest natural cell size for each logical row; this is not masonry lane placement. */
  getRowSize?: (rowIndex: number) => number
  /** Uniform fallback size for O(deviations log deviations) sparse row geometry. */
  defaultRowSize?: number
  /** Bounded row-size overrides keyed by logical row index; requires defaultRowSize. */
  rowSizes?: ReadonlyMap<number, number>
}
export type VirtualRowGeometry = ReturnType<typeof createVirtualRowGeometry>

interface SparseRowSignature {
  rowGap: number
  listOffset: number
  paddingStart: number
  paddingEnd: number
  defaultRowSize: number
  devIndices: Int32Array
  devSizes: Float64Array
}
const sparseSignatures = new WeakMap<object, SparseRowSignature>()

function nonnegative(value: number, name: string): number {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(`Invalid ${name}`)
  return value
}

/** Compare two row geometries in O(deviations) when both are sparse, falling back to O(rows). */
export function isSameVirtualRowGeometry(
  previous: VirtualRowGeometry,
  next: VirtualRowGeometry,
): boolean {
  if (previous === next) return true
  if (
    previous.count !== next.count ||
    previous.columns !== next.columns ||
    previous.totalSize !== next.totalSize
  )
    return false
  const left = sparseSignatures.get(previous)
  const right = sparseSignatures.get(next)
  if (left && right) {
    if (
      left.rowGap !== right.rowGap ||
      left.listOffset !== right.listOffset ||
      left.paddingStart !== right.paddingStart ||
      left.paddingEnd !== right.paddingEnd
    )
      return false
    if (
      left.defaultRowSize === right.defaultRowSize &&
      left.devIndices.length === right.devIndices.length
    ) {
      for (let i = 0; i < left.devIndices.length; i++) {
        if (left.devIndices[i] !== right.devIndices[i] || left.devSizes[i] !== right.devSizes[i])
          return false
      }
      return true
    }
  }
  for (let index = 0; index < next.rowCount; index++) {
    const before = previous.getRow(index)!
    const after = next.getRow(index)!
    if (before.start !== after.start || before.size !== after.size) return false
  }
  return true
}

/** Immutable row-major geometry. Dense O(rows) or sparse O(deviations log deviations) construction. */
export function createVirtualRowGeometry(options: VirtualRowGeometryOptions) {
  const { count, columns, getRowSize } = options
  if (!Number.isSafeInteger(count) || count < 0) throw new RangeError('Invalid item count')
  if (!Number.isSafeInteger(columns) || columns < 1) throw new RangeError('Invalid column count')
  const rowGap = nonnegative(options.rowGap ?? 0, 'row gap')
  const paddingStart = nonnegative(options.paddingStart ?? 0, 'start padding')
  const paddingEnd = nonnegative(options.paddingEnd ?? 0, 'end padding')
  const listOffset = options.listOffset ?? 0
  if (!Number.isFinite(listOffset)) throw new RangeError('Invalid list offset')
  const rowCount = Math.ceil(count / columns)

  function getItemPosition(index: number) {
    if (!Number.isInteger(index) || index < 0 || index >= count) return undefined
    return { rowIndex: Math.floor(index / columns), columnIndex: index % columns }
  }

  if (!getRowSize) {
    if (options.defaultRowSize === undefined)
      throw new RangeError('Virtual row geometry requires getRowSize or defaultRowSize')
    const defaultRowSize = nonnegative(options.defaultRowSize, 'row size')
    const entries: [number, number][] = []
    if (options.rowSizes) {
      for (const [rowIndex, rawSize] of options.rowSizes) {
        if (!Number.isInteger(rowIndex) || rowIndex < 0 || rowIndex >= rowCount) continue
        const size = nonnegative(rawSize, 'row size')
        if (size !== defaultRowSize) entries.push([rowIndex, size])
      }
      entries.sort((left, right) => left[0] - right[0])
    }
    const devCount = entries.length
    const devIndices = new Int32Array(devCount)
    const devSizes = new Float64Array(devCount)
    const devStarts = new Float64Array(devCount)
    const devPrefixDeltas = new Float64Array(devCount)
    const origin = listOffset + paddingStart
    const stride = defaultRowSize + rowGap
    let cumulativeDelta = 0
    for (let i = 0; i < devCount; i++) {
      const [rowIndex, size] = entries[i]!
      devIndices[i] = rowIndex
      devSizes[i] = size
      devStarts[i] = origin + rowIndex * stride + cumulativeDelta
      cumulativeDelta += size - defaultRowSize
      devPrefixDeltas[i] = cumulativeDelta
    }
    const totalSize =
      rowCount > 0
        ? paddingStart +
          rowCount * defaultRowSize +
          (rowCount - 1) * rowGap +
          cumulativeDelta +
          paddingEnd
        : paddingStart + paddingEnd
    if (!Number.isFinite(totalSize) || !Number.isFinite(listOffset + totalSize))
      throw new RangeError('Virtual geometry overflow')

    function rowStart(index: number): { start: number; size: number } {
      let low = 0
      let high = devCount
      while (low < high) {
        const mid = (low + high) >>> 1
        if (devIndices[mid]! < index) low = mid + 1
        else high = mid
      }
      const exact = low < devCount && devIndices[low] === index
      const deltaBefore = low > 0 ? devPrefixDeltas[low - 1]! : 0
      return {
        start: origin + index * stride + deltaBefore,
        size: exact ? devSizes[low]! : defaultRowSize,
      }
    }

    function getRow(index: number): VirtualLogicalRow | undefined {
      if (!Number.isInteger(index) || index < 0 || index >= rowCount) return undefined
      const { start, size } = rowStart(index)
      return {
        index,
        startIndex: index * columns,
        endIndex: Math.min(count, (index + 1) * columns),
        start,
        end: start + size,
        size,
      }
    }

    function findRowAtOffset(offset: number): VirtualLogicalRow | undefined {
      if (!rowCount || !Number.isFinite(offset)) return undefined
      if (offset < origin) return getRow(0)
      let low = 0
      let high = devCount
      while (low < high) {
        const mid = (low + high) >>> 1
        if (devStarts[mid]! <= offset) low = mid + 1
        else high = mid
      }
      const devPosition = low - 1
      const maxIndex = devPosition + 1 < devCount ? devIndices[devPosition + 1]! - 1 : rowCount - 1
      let segmentStartIndex = 0
      let segmentStartOffset = origin
      if (devPosition >= 0) {
        const devRowIndex = devIndices[devPosition]!
        const afterDevStart = devStarts[devPosition]! + devSizes[devPosition]! + rowGap
        if (devRowIndex === maxIndex || offset < afterDevStart) return getRow(devRowIndex)
        segmentStartIndex = devRowIndex + 1
        segmentStartOffset = afterDevStart
      }
      if (stride === 0) return getRow(maxIndex)
      let candidate = Math.min(
        maxIndex,
        segmentStartIndex + Math.floor((offset - segmentStartOffset) / stride),
      )
      if (candidate < maxIndex && rowStart(candidate + 1).start <= offset) candidate++
      else if (candidate > segmentStartIndex && rowStart(candidate).start > offset) candidate--
      return getRow(candidate)
    }

    const geometry = {
      count,
      columns,
      rowCount,
      totalSize,
      getRow,
      getItemPosition,
      findRowAtOffset,
    }
    sparseSignatures.set(geometry, {
      rowGap,
      listOffset,
      paddingStart,
      paddingEnd,
      defaultRowSize,
      devIndices,
      devSizes,
    })
    return geometry
  }

  const starts = new Float64Array(rowCount),
    sizes = new Float64Array(rowCount)
  let length = paddingStart
  for (let index = 0; index < rowCount; index++) {
    starts[index] = listOffset + length
    const size = nonnegative(getRowSize(index), 'row size')
    sizes[index] = size
    length += size + (index < rowCount - 1 ? rowGap : 0)
  }
  const totalSize = length + paddingEnd
  if (!Number.isFinite(totalSize) || !Number.isFinite(listOffset + totalSize))
    throw new RangeError('Virtual geometry overflow')
  function getRow(index: number): VirtualLogicalRow | undefined {
    if (!Number.isInteger(index) || index < 0 || index >= rowCount) return undefined
    const start = starts[index]!,
      size = sizes[index]!
    return {
      index,
      startIndex: index * columns,
      endIndex: Math.min(count, (index + 1) * columns),
      start,
      end: start + size,
      size,
    }
  }
  function findRowAtOffset(offset: number): VirtualLogicalRow | undefined {
    if (!rowCount || !Number.isFinite(offset)) return undefined
    let low = 0,
      high = rowCount - 1
    // A gap belongs to its preceding row. Positions before/after the list clamp to its ends.
    while (low < high) {
      const middle = Math.ceil((low + high) / 2)
      if (starts[middle]! <= offset) low = middle
      else high = middle - 1
    }
    return getRow(low)
  }
  return { count, columns, rowCount, totalSize, getRow, getItemPosition, findRowAtOffset }
}
