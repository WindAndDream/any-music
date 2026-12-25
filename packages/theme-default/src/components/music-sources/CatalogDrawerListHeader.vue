<script setup lang="ts">
import type { CatalogDrawerStateFilter } from '@any-music/ui/catalog'
import AppIcon from '@any-music/ui/components/AppIcon.vue'

import CatalogOperatorActions from './CatalogOperatorActions.vue'

/** 状态、发现入口和会话的受控吸顶区；列表请求与筛选结果由父级管理。 */
const props = defineProps<{
  stateFilter: CatalogDrawerStateFilter
  totalCount: number
  availableCount: number
  unavailableCount: number
  attentionCount: number
  discoveryLabel: string
  discoveryInHeader: boolean
}>()
const emit = defineEmits<{
  'update:stateFilter': [value: CatalogDrawerStateFilter]
  discover: []
}>()
defineSlots<{
  session?: () => unknown
  'title-actions'?: () => unknown
}>()
const stateOrder: readonly CatalogDrawerStateFilter[] = [
  'all',
  'available',
  'unavailable',
  'attention',
]
</script>

<template>
  <header class="catalog-drawers__header" :data-empty="props.totalCount === 0">
    <div v-if="$slots.session" class="catalog-drawers__session">
      <slot name="session" />
    </div>
    <div
      v-if="props.totalCount > 0 || props.discoveryInHeader || $slots['title-actions']"
      class="catalog-drawers__state-toolbar"
    >
      <CatalogOperatorActions
        v-if="props.totalCount > 0"
        class="catalog-drawers__states"
        role="group"
        aria-label="音乐列表状态筛选"
        align="start"
        forward-label="查看更多列表状态"
        back-label="返回前面的列表状态"
      >
        <div
          class="catalog-drawers__state-options"
          :style="{ '--am-state-tab-index': stateOrder.indexOf(props.stateFilter) }"
        >
          <button
            type="button"
            :aria-pressed="props.stateFilter === 'all'"
            @click="emit('update:stateFilter', 'all')"
          >
            全部 {{ props.totalCount }}
          </button>
          <button
            type="button"
            :aria-pressed="props.stateFilter === 'available'"
            @click="emit('update:stateFilter', 'available')"
          >
            可用 {{ props.availableCount }}
          </button>
          <button
            type="button"
            :aria-pressed="props.stateFilter === 'unavailable'"
            @click="emit('update:stateFilter', 'unavailable')"
          >
            不可用 {{ props.unavailableCount }}
          </button>
          <button
            type="button"
            :aria-pressed="props.stateFilter === 'attention'"
            @click="emit('update:stateFilter', 'attention')"
          >
            错误 {{ props.attentionCount }}
          </button>
        </div>
      </CatalogOperatorActions>
      <div
        v-if="props.discoveryInHeader || $slots['title-actions']"
        class="catalog-drawers__title-actions"
      >
        <button
          v-if="props.discoveryInHeader"
          class="catalog-drawers__discover"
          type="button"
          aria-haspopup="dialog"
          @click="emit('discover')"
        >
          <AppIcon name="search" :size="16" />
          <span>{{ props.discoveryLabel }}</span>
        </button>
        <slot name="title-actions" />
      </div>
    </div>
  </header>
</template>

<style scoped lang="scss">
@use '../../styles/collection-chrome';
.catalog-drawers__header {
  /* 桌面工具栏独立吸顶；移动端把会话、发现入口与状态行组合为一个吸顶区。 */
  display: contents;
}
.catalog-drawers__session {
  min-inline-size: 0;
}
.catalog-drawers__state-toolbar {
  @include collection-chrome.toolbar-divider;
  position: sticky;
  z-index: var(--am-z-sticky);
  inset-block-start: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--am-space-3);
  min-inline-size: 0;
  margin-inline: calc(-1 * var(--am-catalog-list-inline-padding));
  padding-inline: var(--am-catalog-list-inline-padding);
  background: var(--am-color-surface-subtle);
}
.catalog-drawers__title-actions {
  grid-column: 2;
  display: flex;
  min-inline-size: 0;
  align-items: center;
  justify-content: flex-end;
  gap: var(--am-space-2);
}
.catalog-drawers__discover {
  display: inline-flex;
  min-block-size: 44px;
  min-inline-size: 0;
  align-items: center;
  justify-content: center;
  gap: var(--am-space-2);
  padding-inline: var(--am-space-3);
  border: 1px solid var(--am-color-primary);
  border-radius: var(--am-radius-control);
  background: var(--am-color-primary);
  color: var(--am-color-on-primary);
  cursor: pointer;
  font: 650 var(--am-font-size-xs) var(--am-font-family);
  touch-action: manipulation;
  transition:
    background-color var(--am-motion-fast) var(--am-ease-standard),
    border-color var(--am-motion-fast) var(--am-ease-standard);
}
.catalog-drawers__discover span {
  min-inline-size: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.catalog-drawers__discover:is(:hover, :focus-visible):not(:disabled) {
  border-color: var(--am-color-primary-hover);
  background: var(--am-color-primary-hover);
}
.catalog-drawers__discover .app-icon {
  flex-shrink: 0;
  transition: transform var(--am-motion-fast) var(--am-ease-emphasized);
}
@media (prefers-reduced-motion: no-preference) {
  .catalog-drawers__discover:is(:hover, :focus-visible):not(:disabled) .app-icon {
    transform: scale(1.12) rotate(-8deg);
  }
}
.catalog-drawers__states {
  --am-operator-actions-background: var(--am-color-surface-subtle);
  justify-self: start;
  max-inline-size: 100%;
  min-inline-size: 0;
}
.catalog-drawers__states :deep(.catalog-operator-actions__content) {
  gap: var(--am-space-1);
}
.catalog-drawers__state-options {
  @include collection-chrome.state-tabs(4);
}
.catalog-drawers__states button:focus-visible,
.catalog-drawers__discover:focus-visible {
  outline: var(--am-focus-ring);
  outline-offset: calc(-1 * var(--am-focus-offset));
}
@media (max-width: 768px) {
  .catalog-drawers__header {
    position: sticky;
    z-index: var(--am-z-sticky);
    inset-block-start: 0;
    display: grid;
    grid-template-areas: 'session actions' 'states states';
    /* 账号按内容收紧；发现入口使用余量，长名称时可退回原有的 80px。 */
    grid-template-columns: minmax(0, max-content) minmax(80px, 1fr);
    align-items: center;
    gap: var(--am-space-2);
    /* Cover the top and side gutters as list cards pass behind the pinned header. */
    margin-inline: calc(-1 * var(--am-catalog-list-inline-padding));
    padding-inline: var(--am-catalog-list-inline-padding);
    padding-block: var(--am-space-4) var(--am-space-2);
    border-block-end: 1px solid var(--am-color-border);
    background: var(--am-color-surface-subtle);
  }
  .catalog-drawers__header[data-empty='true'] {
    grid-template-areas: 'session actions';
  }
  .catalog-drawers__session {
    grid-area: session;
  }
  .catalog-drawers__state-toolbar {
    display: contents;
  }
  .catalog-drawers__title-actions {
    grid-area: actions;
    justify-self: end;
    inline-size: 100%;
    max-inline-size: 50cqi;
  }
  .catalog-drawers__discover {
    flex: 1;
    min-inline-size: 80px;
    gap: var(--am-space-1);
    padding-inline: var(--am-space-2);
  }
  .catalog-drawers__states {
    grid-area: states;
  }
}
@media (prefers-reduced-motion: reduce) {
  .catalog-drawers__states button,
  .catalog-drawers__discover,
  .catalog-drawers__discover .app-icon {
    transition: none;
  }
}
</style>
