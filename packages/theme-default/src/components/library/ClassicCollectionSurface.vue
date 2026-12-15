<script setup lang="ts">
/** Collection surfaces and toolbar spacing share one presentation in every library page. */
defineProps<{
  detail: boolean
  empty: boolean
}>()
defineSlots<{
  controls?: () => unknown
  header?: () => unknown
  default?: () => unknown
}>()
</script>

<template>
  <div
    class="listen-queue__view"
    :class="{ 'listen-queue__view--detail': detail, 'listen-queue__view--empty': empty }"
  >
    <div class="listen-queue__surface">
      <slot name="controls" />
      <div v-if="$slots.header" class="listen-queue__extra"><slot name="header" /></div>
      <slot />
    </div>
  </div>
</template>

<style scoped>
.listen-queue__view {
  display: flex;
  flex: 1 0 auto;
  flex-direction: column;
  inline-size: 100%;
  min-inline-size: 0;
  padding: var(--am-queue-padding);
  padding-block-end: max(var(--am-queue-padding), var(--am-space-6));
  background: var(--am-color-background);
}
.listen-queue__view--detail {
  padding-block-start: 0;
}
.listen-queue__surface {
  display: flex;
  flex: 1 0 auto;
  flex-direction: column;
  inline-size: 100%;
  padding: var(--am-space-2) var(--am-space-3) var(--am-space-4);
  background: var(--am-color-surface-subtle);
}
.listen-queue__view--detail .listen-queue__surface {
  padding-block: 0;
  background: transparent;
}
.listen-queue__view--detail :deep(.listen-queue__results) {
  /* Keep the sticky heading's gap outside the gray song surface, as in Discover. */
  flex: 1 0 auto;
  margin-inline: calc(-1 * var(--am-space-3));
  padding: var(--am-space-4) var(--am-space-3);
  background: var(--am-color-surface-subtle);
}
.listen-queue__view--empty :deep(.listen-queue__list) {
  display: flex;
  flex: 1 0 auto;
  flex-direction: column;
}
.listen-queue__extra {
  margin-block-end: var(--am-space-3);
}
</style>
