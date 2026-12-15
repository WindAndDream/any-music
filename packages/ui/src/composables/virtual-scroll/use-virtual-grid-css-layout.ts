import { computed, shallowRef, toValue, watch } from 'vue'
import type { MaybeRefOrGetter } from 'vue'

export interface VirtualGridCssLayout {
  columns: number
  columnGap: number
  rowGap: number
}

function readGap(value: string) {
  if (value === 'normal') return 0
  if (!/^\d+(?:\.\d+)?px$/.test(value)) throw new RangeError('Invalid resolved grid gap')
  return Number.parseFloat(value)
}

/** Read browser-resolved tracks: CSS remains the authority for density and media boundaries. */
export function readVirtualGridCssLayout(
  style: Pick<CSSStyleDeclaration, 'gridTemplateColumns' | 'columnGap' | 'rowGap'> &
    Partial<Pick<CSSStyleDeclaration, 'gridAutoColumns'>>,
): VirtualGridCssLayout | undefined {
  // A live computed style can resolve and serialize the used track sizes on each access.
  const template = style.gridTemplateColumns.trim()
  if (!template || template === 'none') return undefined
  const tracks = template.split(/\s+/)
  if (!tracks.length || !tracks.every((track) => /^\d+(?:\.\d+)?px$/.test(track)))
    throw new RangeError('Virtual grid requires resolved pixel tracks')
  let columns = tracks.length
  // Our positive explicit tracks use auto-fill/minmax. During shrink, old positive cell
  // placements temporarily create trailing implicit columns; resolved CSS includes those
  // too. The controlled surface fixes implicit tracks at exactly 0px so they cannot feed
  // their stale count back into placement (or acquire fractional intrinsic widths).
  if (style.gridAutoColumns === '0px')
    while (columns && Number.parseFloat(tracks[columns - 1]!) === 0) columns--
  if (!columns) return undefined
  return {
    columns,
    columnGap: readGap(style.columnGap),
    rowGap: readGap(style.rowGap),
  }
}

/** One view resize listener covers viewport media changes even when the scroll root stays fixed. */
export function useVirtualGridCssLayout(options: {
  element: MaybeRefOrGetter<HTMLElement | null>
  width: MaybeRefOrGetter<number>
  layoutGeneration?: MaybeRefOrGetter<string | number>
}) {
  const layout = shallowRef<VirtualGridCssLayout>({ columns: 1, columnGap: 0, rowGap: 0 })
  let refresh: ((force?: boolean) => void) | undefined
  watch(
    () => toValue(options.element),
    (element, _previous, onCleanup) => {
      refresh = undefined
      if (!element) return
      const view = element.ownerDocument.defaultView
      if (!view) return
      let active = true
      let lastWidth: number | undefined
      let lastGeneration: string | number | undefined
      let hasRead = false
      const read = (force = false) => {
        const width = toValue(options.width)
        const generation = toValue(options.layoutGeneration)
        if (!active || !element.isConnected || toValue(options.element) !== element || width <= 0)
          return
        if (!force && hasRead && width === lastWidth && generation === lastGeneration) return
        if (element.getBoundingClientRect().width <= 0) return
        const next = readVirtualGridCssLayout(view.getComputedStyle(element))
        if (!next) return
        hasRead = true
        lastWidth = width
        lastGeneration = generation
        const current = layout.value
        if (
          current.columns !== next.columns ||
          current.columnGap !== next.columnGap ||
          current.rowGap !== next.rowGap
        )
          layout.value = next
      }
      const handleResize = () => read(true)
      refresh = read
      view.addEventListener('resize', handleResize)
      onCleanup(() => {
        active = false
        view.removeEventListener('resize', handleResize)
        refresh = undefined
      })
    },
    { immediate: true, flush: 'post' },
  )
  // Container animation changes width every frame, not the listener's owning element.
  // Keep one subscription and batch width/density reads after the corresponding DOM patch.
  watch(
    [
      () => toValue(options.element),
      () => toValue(options.width),
      () => toValue(options.layoutGeneration),
    ],
    () => refresh?.(false),
    { immediate: true, flush: 'post' },
  )
  return { layout: computed(() => layout.value), refresh: () => refresh?.(true) }
}
