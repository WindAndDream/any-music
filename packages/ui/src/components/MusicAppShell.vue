<script setup lang="ts">
import { computed, nextTick, provide, shallowRef, useTemplateRef, watch } from 'vue'

import { useBackHandler } from '../composables/use-back-navigation'
import { useOverlayKeyboard } from '../composables/use-overlay-keyboard'
import { sidebarTransitionKey } from '../composables/use-sidebar-grid-motion'
import type { SidebarTransitionState } from '../composables/use-sidebar-grid-motion'
interface Props {
  /** Userscript overlays the host page; desktop and mobile webviews embed the same shell in a root. */
  presentation?: 'overlay' | 'embedded'
  sidebarSide?: 'left' | 'right'
  sidebarCollapsed?: boolean
  mobileDrawerOpen?: boolean
  /** 顶层运行时提供窄屏判定，使已关闭的抽屉从辅助技术导航树中退出。 */
  mobileLayout?: boolean
  /** 业务弹层打开时让壳层内容失焦，overlays 插槽本身仍保持可交互。 */
  modalOpen?: boolean
  /** 播放器自身承载模态详情时只暂停其他区域，不能把 player 插槽一起 inert。 */
  playerModalOpen?: boolean
  hasPlayer?: boolean
  hasMobileNavigation?: boolean
}

const props = withDefaults(defineProps<Props>(), {
  presentation: 'overlay',
  sidebarSide: 'left',
  sidebarCollapsed: false,
  mobileDrawerOpen: false,
  mobileLayout: false,
  modalOpen: false,
  playerModalOpen: false,
  hasPlayer: true,
  hasMobileNavigation: true,
})

const emit = defineEmits<{
  closeMobileDrawer: []
}>()
const isMobileDrawerOpen = computed(() => props.mobileLayout && props.mobileDrawerOpen)
useBackHandler({
  active: () => isMobileDrawerOpen.value && !props.modalOpen,
  layer: 'drawer',
  handle: () => emit('closeMobileDrawer'),
})

const shell = useTemplateRef<HTMLElement>('shell')
const sidebar = useTemplateRef<HTMLElement>('sidebar')
const mobileNavigation = useTemplateRef<HTMLElement>('mobileNavigation')
const previousFocus = shallowRef<HTMLElement>()
const mobileNavigationHeight = shallowRef(0)
const isMobileDrawerTransitioning = shallowRef(false)
const isSidebarTransitioning = shallowRef(false)
const sidebarRailDelta = shallowRef<number>()
const sidebarRailTravel = shallowRef<number>()
const sidebarRailDurationMs = shallowRef<number>()

function parsePx(value: string | undefined): number {
  const trimmed = value?.trim()
  return trimmed && trimmed.endsWith('px') ? Number.parseFloat(trimmed) : Number.NaN
}

function parseDurationMs(value: string | undefined): number {
  const trimmed = value?.trim()
  if (!trimmed) return 220
  const parsed = Number.parseFloat(trimmed) * (trimmed.endsWith('ms') ? 1 : 1000)
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 220
}

const shellStyle = computed<Record<string, string> | undefined>(() => {
  const style: Record<string, string> = {}
  if (mobileNavigationHeight.value) {
    style['--am-shell-mobile-navigation-offset'] = `${mobileNavigationHeight.value}px`
  }
  if (isSidebarTransitioning.value && sidebarRailTravel.value !== undefined) {
    style['--am-shell-rail-travel'] = `${sidebarRailTravel.value}px`
    if (sidebarRailDurationMs.value !== undefined) {
      style['--am-shell-rail-duration'] = `${sidebarRailDurationMs.value}ms`
    }
  }
  return Object.keys(style).length ? style : undefined
})

provide(
  sidebarTransitionKey,
  computed<SidebarTransitionState | undefined>(() =>
    isSidebarTransitioning.value
      ? {
          side: props.sidebarSide,
          direction: props.sidebarCollapsed ? 'collapse' : 'expand',
          railDelta: sidebarRailDelta.value,
        }
      : undefined,
  ),
)

watch(
  [() => props.mobileLayout, () => props.sidebarCollapsed, () => props.sidebarSide],
  ([isMobile, isCollapsed, side], [wasMobile, wasCollapsed, previousSide], onCleanup) => {
    const element = shell.value
    const view = element?.ownerDocument.defaultView
    if (
      isMobile ||
      wasMobile ||
      side !== previousSide ||
      isCollapsed === wasCollapsed ||
      !view ||
      typeof element?.getAnimations !== 'function' ||
      view.matchMedia('(prefers-reduced-motion: reduce)').matches
    ) {
      isSidebarTransitioning.value = false
      sidebarRailDelta.value = undefined
      sidebarRailTravel.value = undefined
      sidebarRailDurationMs.value = undefined
      return
    }

    const style = view.getComputedStyle?.(element)
    const expanded = parsePx(style?.getPropertyValue('--am-size-sidebar-expanded'))
    const collapsed = parsePx(style?.getPropertyValue('--am-size-sidebar-collapsed'))
    const railDelta =
      Number.isFinite(expanded) && Number.isFinite(collapsed) && expanded > collapsed
        ? expanded - collapsed
        : undefined
    sidebarRailDelta.value = railDelta
    const currentRailWidth =
      railDelta !== undefined && typeof sidebar.value?.getBoundingClientRect === 'function'
        ? sidebar.value.getBoundingClientRect().width
        : Number.NaN
    const targetRailWidth = isCollapsed ? collapsed : expanded
    const rawTravel =
      railDelta !== undefined && Number.isFinite(currentRailWidth) && currentRailWidth > 0
        ? Math.abs(targetRailWidth - currentRailWidth)
        : Number.NaN
    if (railDelta !== undefined && rawTravel > 0.5 && rawTravel < railDelta - 0.5) {
      const normalDuration = parseDurationMs(style?.getPropertyValue('--am-motion-normal'))
      sidebarRailTravel.value = Math.round(rawTravel * 100) / 100
      sidebarRailDurationMs.value = Math.max(
        1,
        Math.round(normalDuration * (rawTravel / railDelta)),
      )
    } else {
      sidebarRailTravel.value = undefined
      sidebarRailDurationMs.value = undefined
    }
    isSidebarTransitioning.value = true
    let active = true
    let frame = 0
    const finish = () => {
      if (!active) return
      isSidebarTransitioning.value = false
      sidebarRailTravel.value = undefined
      sidebarRailDurationMs.value = undefined
    }
    const afterLayout = (callback: () => void) => {
      frame = view.requestAnimationFrame(() => {
        frame = view.requestAnimationFrame(callback)
      })
    }
    const trackRailMotion = () => {
      // Track the actual transition so cancellation or a coalesced toggle also settles.
      const transition = element
        .getAnimations()
        .find(
          (animation) =>
            'transitionProperty' in animation &&
            animation.transitionProperty === 'grid-template-columns',
        )
      if (transition) void transition.finished.then(finish, finish)
      else finish()
    }
    afterLayout(trackRailMotion)
    onCleanup(() => {
      active = false
      view.cancelAnimationFrame(frame)
    })
  },
)

watch(
  [() => props.mobileLayout, isMobileDrawerOpen, () => props.sidebarSide],
  ([isMobile, isOpen, side], [wasMobile, wasOpen, previousSide]) => {
    // 断点切换会把桌面侧栏重排成宽抽屉；只为同一移动布局内的主动开合启用退场延迟。
    isMobileDrawerTransitioning.value =
      isMobile && wasMobile && side === previousSide && isOpen !== wasOpen
  },
)

function handleSidebarTransitionEnd(event: TransitionEvent): void {
  // 内部文字过渡也会冒泡，且淡出早于滑动结束；不能提前隐藏仍在退场的抽屉。
  if (event.target === event.currentTarget && event.propertyName === 'transform') {
    isMobileDrawerTransitioning.value = false
  }
}

watch(
  mobileNavigation,
  (element, _, onCleanup) => {
    if (!element || typeof ResizeObserver === 'undefined') return
    // 底栏安全区可让实际高度超过 token；操作条须跟随真实高度完整覆盖它。
    const observer = new ResizeObserver(() => {
      mobileNavigationHeight.value = element.offsetHeight
    })
    observer.observe(element)
    onCleanup(() => {
      observer.disconnect()
      mobileNavigationHeight.value = 0
    })
  },
  { flush: 'post' },
)

watch(isMobileDrawerOpen, async (isOpen, _, onCleanup) => {
  let active = true
  onCleanup(() => {
    active = false
  })
  if (isOpen) {
    const root = sidebar.value?.getRootNode()
    previousFocus.value =
      root instanceof ShadowRoot && root.activeElement instanceof HTMLElement
        ? root.activeElement
        : undefined
  }
  // 关闭补丁会同时移除顶部栏的 inert；过早聚焦会被浏览器静默拒绝。
  await nextTick()
  if (!active) return
  if (!isOpen) {
    if (previousFocus.value?.isConnected) previousFocus.value.focus({ preventScroll: true })
    previousFocus.value = undefined
    return
  }
  sidebar.value?.querySelector<HTMLElement>('button:not([disabled]), a[href]')?.focus({
    preventScroll: true,
  })
})

function handleKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Tab' || !sidebar.value) return

  // 移动导航声明为模态对话框时，键盘焦点也必须留在抽屉中，不能落到被遮罩的产品内容。
  const focusable = [
    ...sidebar.value.querySelectorAll<HTMLElement>(
      'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])',
    ),
  ]
  const first = focusable[0]
  const last = focusable.at(-1)
  if (!first || !last) {
    event.preventDefault()
    sidebar.value.focus()
    return
  }
  const root = sidebar.value.getRootNode()
  const active = root instanceof ShadowRoot ? root.activeElement : document.activeElement
  if (event.shiftKey && active === first) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && active === last) {
    event.preventDefault()
    first.focus()
  }
}

useOverlayKeyboard({
  active: () => isMobileDrawerOpen.value && !props.modalOpen && !props.playerModalOpen,
  layer: 'drawer',
  onEscape: () => emit('closeMobileDrawer'),
  onTab: handleKeydown,
})

defineSlots<{
  sidebar?: () => unknown
  header?: () => unknown
  default?: () => unknown
  player?: () => unknown
  mobileNavigation?: () => unknown
  overlays?: () => unknown
}>()
</script>

<template>
  <section
    ref="shell"
    class="music-app-shell"
    :class="{
      'music-app-shell--overlay': props.presentation === 'overlay',
      'music-app-shell--embedded': props.presentation === 'embedded',
      'music-app-shell--sidebar-collapsed': props.sidebarCollapsed,
      'music-app-shell--sidebar-transition': isSidebarTransitioning,
      'music-app-shell--mobile-drawer-open': isMobileDrawerOpen,
      'music-app-shell--mobile-drawer-transition': isMobileDrawerTransitioning,
      'music-app-shell--without-player': !props.hasPlayer,
      'music-app-shell--without-mobile-navigation': !props.hasMobileNavigation,
    }"
    :data-sidebar-side="props.sidebarSide"
    :style="shellStyle"
  >
    <button
      v-if="isMobileDrawerOpen"
      class="music-app-shell__scrim"
      type="button"
      aria-label="关闭功能导航"
      @click="emit('closeMobileDrawer')"
    ></button>
    <aside
      id="am-product-navigation"
      ref="sidebar"
      class="music-app-shell__sidebar"
      :role="isMobileDrawerOpen ? 'dialog' : undefined"
      :aria-modal="isMobileDrawerOpen ? 'true' : undefined"
      :aria-label="isMobileDrawerOpen ? '功能导航' : undefined"
      :aria-hidden="props.mobileLayout && !isMobileDrawerOpen ? 'true' : undefined"
      :tabindex="isMobileDrawerOpen ? -1 : undefined"
      :inert="
        props.modalOpen || props.playerModalOpen || (props.mobileLayout && !isMobileDrawerOpen)
          ? true
          : undefined
      "
      @transitionend="handleSidebarTransitionEnd"
    >
      <slot name="sidebar" />
    </aside>
    <div
      class="music-app-shell__header"
      :inert="isMobileDrawerOpen || props.modalOpen || props.playerModalOpen ? true : undefined"
    >
      <slot name="header" />
    </div>
    <main
      class="music-app-shell__content"
      data-am-scroll-key="workspace"
      :inert="isMobileDrawerOpen || props.modalOpen || props.playerModalOpen ? true : undefined"
    >
      <slot />
    </main>
    <div
      v-if="props.hasPlayer"
      class="music-app-shell__player"
      :inert="isMobileDrawerOpen || props.modalOpen ? true : undefined"
    >
      <slot name="player" />
    </div>
    <div
      v-if="props.hasMobileNavigation"
      ref="mobileNavigation"
      class="music-app-shell__mobile-navigation"
      :inert="isMobileDrawerOpen || props.modalOpen || props.playerModalOpen ? true : undefined"
    >
      <slot name="mobileNavigation" />
    </div>
    <div class="music-app-shell__overlays">
      <slot name="overlays" />
    </div>
  </section>
</template>

<style scoped>
.music-app-shell {
  --am-shell-mobile-navigation-offset: 0px;
  container: am-shell / inline-size;
  position: absolute;
  inset: 0;
  display: grid;
  grid-template:
    'sidebar header' auto
    'sidebar content' minmax(0, 1fr)
    'sidebar player' auto
    / var(--am-size-sidebar) minmax(0, 1fr);
  overflow: hidden;
  border: 1px solid var(--am-color-border);
  border-radius: var(--am-radius-overlay);
  background: var(--am-color-background);
  box-shadow: var(--am-shadow-overlay);
  color: var(--am-color-text);
  isolation: isolate;
}

.music-app-shell--sidebar-transition {
  /* Animate the shared track so the rail, header, content and player keep the same moving edge. */
  transition: grid-template-columns var(--am-motion-normal) var(--am-ease-emphasized);
}

.music-app-shell--overlay {
  position: fixed;
  inset: var(--am-space-3);
}

.music-app-shell--embedded {
  border: 0;
  border-radius: 0;
}

.music-app-shell[data-sidebar-side='right'] {
  grid-template:
    'header sidebar' auto
    'content sidebar' minmax(0, 1fr)
    'player sidebar' auto
    / minmax(0, 1fr) var(--am-size-sidebar);
}

.music-app-shell--sidebar-collapsed {
  --am-size-sidebar: var(--am-size-sidebar-collapsed);
}

.music-app-shell__sidebar {
  /* 系统导航始终盖过非模态批量操作条，仍低于筛选器和确认框。 */
  z-index: var(--am-z-drawer);
  grid-area: sidebar;
  min-inline-size: 0;
  overflow: hidden;
  border-inline-end: 1px solid var(--am-color-border);
  background: var(--am-color-surface);
}

.music-app-shell[data-sidebar-side='right'] .music-app-shell__sidebar {
  border-inline-start: 1px solid var(--am-color-border);
  border-inline-end: 0;
}

.music-app-shell__header {
  container: am-top-bar / inline-size;
  z-index: var(--am-z-sticky);
  grid-area: header;
  min-inline-size: 0;
}

.music-app-shell__content {
  container: am-content / inline-size;
  display: flex;
  flex-direction: column;
  grid-area: content;
  min-inline-size: 0;
  min-block-size: 0;
  /* Never spawn a transient horizontal scrollbar while inner cards/controls animate across the rail edge. */
  overflow: hidden auto;
  overscroll-behavior: contain;
  scrollbar-gutter: stable;
  scroll-padding-block-end: var(--am-space-6);
}

@media (width > 768px) and (prefers-reduced-motion: no-preference) {
  .music-app-shell__sidebar {
    contain: layout style paint;
  }

  .music-app-shell--sidebar-transition {
    /* Clip the overhang without creating a horizontal scroll position that focus can move. */
    overflow: clip;
  }

  .music-app-shell--sidebar-transition > .music-app-shell__content {
    /* Keep the scroll container fixed at the collapsed-rail width anchored to the far edge during
       both expand and collapse so the far-side gutter and scrollbar never jump, and avoid moving
       the scroll container on the main thread or toggling will-change: transform. Publish all
       side-dependent motion tokens here so themes stay side-agnostic while animating surface
       edges and rail-adjacent controls cleanly across left and right sidebars. */
    --am-shell-rail-delta: calc(var(--am-size-sidebar-expanded) - var(--am-size-sidebar-collapsed));
    --am-shell-expand-inset-start: var(--am-shell-rail-delta);
    --am-shell-expand-inset-end: 0px;
    --am-shell-surface-inset-start: calc(
      -1 * var(--am-shell-rail-travel, var(--am-shell-rail-delta))
    );
    --am-shell-surface-inset-end: auto;
    --am-shell-surface-origin: calc(100% - 2px) 50%;
    --am-shell-toolbar-origin: 100% 50%;
    --am-shell-control-start-from: calc(
      -1 * var(--am-shell-rail-travel, var(--am-shell-rail-delta))
    );
    --am-shell-control-end-from: 0px;
    --am-shell-control-start-play: am-shell-control-expand;
    --am-shell-control-end-play: none;
    --am-shell-center-from: calc(-0.5 * var(--am-shell-rail-travel, var(--am-shell-rail-delta)));
    --am-shell-center-play: am-shell-center-expand;
    inline-size: calc(100cqi - var(--am-size-sidebar-collapsed));
    justify-self: end;
    box-sizing: border-box;
    padding-inline-start: var(--am-shell-expand-inset-start);
  }

  .music-app-shell--sidebar-transition[data-sidebar-side='right'] > .music-app-shell__content {
    --am-shell-expand-inset-start: 0px;
    --am-shell-expand-inset-end: var(--am-shell-rail-delta);
    --am-shell-surface-inset-start: auto;
    --am-shell-surface-inset-end: calc(
      -1 * var(--am-shell-rail-travel, var(--am-shell-rail-delta))
    );
    --am-shell-surface-origin: 2px 50%;
    --am-shell-toolbar-origin: 0% 50%;
    --am-shell-control-start-from: 0px;
    --am-shell-control-end-from: var(--am-shell-rail-travel, var(--am-shell-rail-delta));
    --am-shell-control-start-play: none;
    --am-shell-control-end-play: am-shell-control-expand;
    --am-shell-center-from: calc(0.5 * var(--am-shell-rail-travel, var(--am-shell-rail-delta)));
    --am-shell-center-play: am-shell-center-expand;
    justify-self: start;
    padding-inline-start: 0;
    padding-inline-end: var(--am-shell-expand-inset-end);
  }

  .music-app-shell--sidebar-transition.music-app-shell--sidebar-collapsed
    > .music-app-shell__content {
    /* Collapse keeps the same far-edge anchor and clears rail-side padding so the wider layout
       commits once without per-frame scroll-container shifting or far-side overhang clipping. */
    --am-shell-collapse-edge: 0%;
    --am-shell-collapse-align: -100%;
    --am-shell-collapse-from: var(--am-shell-rail-travel, var(--am-shell-rail-delta));
    --am-shell-control-start-from: var(--am-shell-rail-travel, var(--am-shell-rail-delta));
    --am-shell-control-end-from: 0px;
    --am-shell-control-start-play: am-shell-control-collapse;
    --am-shell-control-end-play: none;
    --am-shell-center-from: calc(0.5 * var(--am-shell-rail-travel, var(--am-shell-rail-delta)));
    --am-shell-center-play: am-shell-center-collapse;
    padding-inline: 0;
  }

  .music-app-shell--sidebar-transition.music-app-shell--sidebar-collapsed[data-sidebar-side='right']
    > .music-app-shell__content {
    --am-shell-collapse-edge: 100%;
    --am-shell-collapse-align: 0%;
    --am-shell-collapse-from: calc(-1 * var(--am-shell-rail-travel, var(--am-shell-rail-delta)));
    --am-shell-control-start-from: 0px;
    --am-shell-control-end-from: calc(-1 * var(--am-shell-rail-travel, var(--am-shell-rail-delta)));
    --am-shell-control-start-play: none;
    --am-shell-control-end-play: am-shell-control-collapse;
    --am-shell-center-from: calc(-0.5 * var(--am-shell-rail-travel, var(--am-shell-rail-delta)));
    --am-shell-center-play: am-shell-center-collapse;
  }
}

.music-app-shell__player {
  /* 播放器按实际可用宽度收敛布局，避免侧栏占位后仍误用视口级桌面排版。 */
  container: am-player / inline-size;
  z-index: var(--am-z-player);
  grid-area: player;
  min-inline-size: 0;
}

.music-app-shell__mobile-navigation {
  display: none;
}

.music-app-shell__overlays {
  display: contents;
}

.music-app-shell__scrim {
  display: none;
}

@supports (height: 100dvh) {
  .music-app-shell--overlay {
    block-size: calc(100dvh - 2 * var(--am-space-3));
  }
}

/* 桌面宽度只由受控收起状态决定；媒体查询仅负责切换移动抽屉布局。 */
@media (max-width: 768px) {
  .music-app-shell,
  .music-app-shell[data-sidebar-side='right'] {
    --am-shell-mobile-navigation-offset: var(--am-mobile-navigation-height);
    inset: 0;
    block-size: 100vh;
    block-size: 100dvh;
    grid-template:
      'header' auto
      'content' minmax(0, 1fr)
      'player' auto
      'mobile-navigation' auto
      / minmax(0, 1fr);
    border: 0;
    border-radius: 0;
    transition: none;
  }

  .music-app-shell--without-player,
  .music-app-shell--without-player[data-sidebar-side='right'] {
    grid-template-rows: auto minmax(0, 1fr) 0 auto;
  }

  .music-app-shell--without-mobile-navigation,
  .music-app-shell--without-mobile-navigation[data-sidebar-side='right'] {
    --am-shell-mobile-navigation-offset: 0px;
    grid-template-rows: auto minmax(0, 1fr) auto 0;
  }

  .music-app-shell__sidebar {
    position: absolute;
    z-index: var(--am-z-drawer);
    inset-block: 0;
    inset-inline-start: 0;
    inline-size: min(304px, 86cqi);
    border: 0;
    border-inline-end: 1px solid var(--am-color-border);
    box-shadow: var(--am-shadow-overlay);
    opacity: 0;
    pointer-events: none;
    overscroll-behavior: contain;
    transform: translateX(-100%);
    visibility: hidden;
    transition: none;
  }

  .music-app-shell--mobile-drawer-transition .music-app-shell__sidebar {
    transition:
      transform var(--am-motion-slow) var(--am-ease-emphasized),
      opacity var(--am-motion-normal) var(--am-ease-standard),
      visibility 0s linear var(--am-motion-slow);
  }

  .music-app-shell[data-sidebar-side='right'] .music-app-shell__sidebar {
    inset-inline: auto 0;
    border-inline-start: 1px solid var(--am-color-border);
    border-inline-end: 0;
    transform: translateX(100%);
  }

  /* 与右侧定位规则保持相同优先级，确保左右抽屉打开后都能回到原点。 */
  .music-app-shell.music-app-shell--mobile-drawer-open .music-app-shell__sidebar {
    opacity: 1;
    pointer-events: auto;
    transform: translateX(0);
    visibility: visible;
    transition-delay: 0s;
  }

  .music-app-shell__scrim {
    position: absolute;
    z-index: calc(var(--am-z-drawer) - 1);
    inset: 0;
    display: block;
    padding: 0;
    border: 0;
    background: var(--am-color-scrim);
    backdrop-filter: blur(2px);
  }

  .music-app-shell__mobile-navigation {
    z-index: var(--am-z-navigation);
    grid-area: mobile-navigation;
    display: block;
  }
}

@media (prefers-reduced-motion: reduce) {
  .music-app-shell--sidebar-transition,
  .music-app-shell--mobile-drawer-transition .music-app-shell__sidebar {
    transition: none;
  }
}
</style>
