<script setup lang="ts">
import { AppIcon } from '@any-music/ui'
import { computed } from 'vue'

import type { BackendStartupAlert } from '../platform/backend-session-store'

/** 受控顶部后端启动失效提示；复用 AppToast 令牌，提供重试、修改接口与关闭操作。 */
const {
  alert,
  busy = false,
  retryLabel = '重试',
  retryingLabel = '正在重试…',
  settingsLabel = '修改接口',
  dismissLabel = '关闭',
} = defineProps<{
  alert?: BackendStartupAlert
  busy?: boolean
  retryLabel?: string
  retryingLabel?: string
  settingsLabel?: string
  dismissLabel?: string
}>()

const emit = defineEmits<{
  retry: []
  openSettings: []
  dismiss: []
}>()

const tone = computed<'warning' | 'error'>(() =>
  alert?.reason === 'local-backend-stopped' || alert?.reason === 'auth-expired'
    ? 'warning'
    : 'error',
)

const alertKey = computed(() =>
  alert ? `${alert.reason}:${alert.targetUrl}:${alert.message}` : '',
)

const showTargetUrl = computed(() => {
  if (!alert?.targetUrl) return false
  return !alert.message.includes(alert.targetUrl)
})
</script>

<template>
  <div class="backend-startup-alert" role="alert" aria-live="assertive" aria-atomic="true">
    <Transition name="am-startup-alert" mode="out-in">
      <section
        v-if="alert"
        :key="alertKey"
        class="backend-startup-alert__card"
        :data-tone="tone"
        :data-reason="alert.reason"
        :data-target-url="alert.targetUrl || undefined"
        :aria-busy="busy ? 'true' : undefined"
      >
        <div class="backend-startup-alert__header">
          <AppIcon class="backend-startup-alert__icon" name="warning" :size="20" />
          <div class="backend-startup-alert__content">
            <strong class="backend-startup-alert__title">{{ alert.title }}</strong>
            <p class="backend-startup-alert__message">{{ alert.message }}</p>
            <code v-if="showTargetUrl" class="backend-startup-alert__url">{{
              alert.targetUrl
            }}</code>
          </div>
        </div>
        <div class="backend-startup-alert__actions">
          <button
            type="button"
            class="backend-startup-alert__btn backend-startup-alert__btn--primary"
            :disabled="busy"
            @click="emit('retry')"
          >
            <AppIcon name="refresh" :size="15" />
            <span>{{ busy ? retryingLabel : retryLabel }}</span>
          </button>
          <button type="button" class="backend-startup-alert__btn" @click="emit('openSettings')">
            <AppIcon name="settings" :size="15" />
            <span>{{ settingsLabel }}</span>
          </button>
          <button
            type="button"
            class="backend-startup-alert__btn backend-startup-alert__btn--ghost"
            :aria-label="dismissLabel"
            @click="emit('dismiss')"
          >
            <AppIcon name="close" :size="15" />
            <span>{{ dismissLabel }}</span>
          </button>
        </div>
      </section>
    </Transition>
  </div>
</template>

<style scoped>
.backend-startup-alert {
  position: fixed;
  z-index: calc(var(--am-z-dialog) + 2);
  inset-block-start: max(var(--am-space-4), env(safe-area-inset-top));
  inset-inline: var(--am-space-4);
  display: flex;
  justify-content: center;
  pointer-events: none;
}

.backend-startup-alert__card {
  --am-toast-color: var(--am-color-danger);
  --am-toast-background: var(--am-color-danger-container);
  display: grid;
  gap: var(--am-space-3);
  inline-size: min(100%, 620px);
  padding: var(--am-space-3) var(--am-space-4);
  border: 1px solid color-mix(in srgb, var(--am-toast-color) 40%, var(--am-color-border));
  border-radius: var(--am-radius-overlay);
  background: var(--am-toast-background);
  box-shadow: var(--am-shadow-card);
  color: color-mix(in srgb, var(--am-toast-color) 82%, var(--am-color-text));
  font-size: var(--am-font-size-sm);
  line-height: 1.5;
  text-align: start;
  pointer-events: auto;
}

.backend-startup-alert__card[data-tone='warning'] {
  --am-toast-color: var(--am-color-warning);
  --am-toast-background: var(--am-color-warning-container);
}

.backend-startup-alert__card[data-tone='error'] {
  --am-toast-color: var(--am-color-danger);
  --am-toast-background: var(--am-color-danger-container);
}

.backend-startup-alert__header {
  display: flex;
  align-items: flex-start;
  gap: var(--am-space-3);
  min-inline-size: 0;
}

.backend-startup-alert__icon {
  flex: 0 0 auto;
  margin-block-start: 2px;
  color: var(--am-toast-color);
}

.backend-startup-alert__content {
  display: grid;
  gap: var(--am-space-1);
  min-inline-size: 0;
  flex: 1 1 auto;
  -webkit-user-select: text;
  user-select: text;
}

.backend-startup-alert__title {
  margin: 0;
  font-size: var(--am-font-size-sm);
  font-weight: 650;
  line-height: 1.4;
  overflow-wrap: anywhere;
}

.backend-startup-alert__message {
  margin: 0;
  font-size: var(--am-font-size-xs);
  line-height: 1.5;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.backend-startup-alert__url {
  justify-self: start;
  max-inline-size: 100%;
  padding: 2px var(--am-space-2);
  border-radius: var(--am-radius-detail);
  background: color-mix(in srgb, var(--am-color-surface) 72%, transparent);
  font-size: var(--am-font-size-xs);
  overflow-wrap: anywhere;
}

.backend-startup-alert__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: var(--am-space-2);
}

.backend-startup-alert__btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--am-space-1);
  min-block-size: 36px;
  padding: 0 var(--am-space-3);
  border: 1px solid color-mix(in srgb, var(--am-toast-color) 32%, var(--am-color-border-strong));
  border-radius: var(--am-radius-control);
  background: color-mix(in srgb, var(--am-color-surface) 84%, transparent);
  color: var(--am-color-text);
  font: inherit;
  font-size: var(--am-font-size-xs);
  font-weight: 600;
  cursor: pointer;
}

.backend-startup-alert__btn:hover:not(:disabled) {
  background: var(--am-color-surface);
}

.backend-startup-alert__btn:focus-visible {
  outline: var(--am-focus-ring);
  outline-offset: var(--am-focus-offset);
}

.backend-startup-alert__btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.backend-startup-alert__btn--primary {
  border-color: var(--am-color-primary);
  background: var(--am-color-primary);
  color: var(--am-color-on-primary);
}

.backend-startup-alert__btn--primary:hover:not(:disabled) {
  background: var(--am-color-primary-hover);
}

.backend-startup-alert__btn--ghost {
  border-color: transparent;
  background: transparent;
  color: inherit;
}

.backend-startup-alert__btn--ghost:hover:not(:disabled) {
  background: color-mix(in srgb, var(--am-toast-color) 12%, transparent);
}

@media (pointer: coarse) {
  .backend-startup-alert__btn {
    min-block-size: 40px;
  }
}

.am-startup-alert-enter-active,
.am-startup-alert-leave-active {
  transition:
    transform 240ms var(--am-ease-emphasized),
    opacity 240ms var(--am-ease-standard);
}

.am-startup-alert-enter-from,
.am-startup-alert-leave-to {
  opacity: 0;
  transform: translateY(calc(-100% - var(--am-space-4)));
}

@media (prefers-reduced-motion: reduce) {
  .am-startup-alert-enter-active,
  .am-startup-alert-leave-active {
    transition: none;
  }
}
</style>
