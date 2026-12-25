<script setup lang="ts">
import { AppIcon } from '@any-music/ui'
import { computed, onScopeDispose, watch } from 'vue'

import {
  backendPlatformSummary,
  type BackendAccountSettingsController,
} from '../platform/use-backend-account-settings'

const props = defineProps<{
  settings: BackendAccountSettingsController
  connected: boolean
  title?: string
  description?: string
  detailOpenChange?: (open: boolean) => void
}>()

const busy = computed(() => props.settings.busy.value || props.settings.checking.value)
const hasEnabledAccounts = computed(() =>
  props.settings.accounts.value.some(
    (account) =>
      account.enabled &&
      props.settings.platforms.some((platform) => platform.id === account.platformId),
  ),
)

const platformRows = computed(() =>
  props.settings.platforms.map((platform) => ({
    id: platform.id,
    name: platform.name,
    summary: backendPlatformSummary(props.settings.accounts.value, platform.id),
  })),
)

// The protected account popup suspends settings while this overview is mounted.
watch(props.settings.detailOpen, (open) => props.detailOpenChange?.(open), { immediate: true })
// App owns session closure; presentation disposal releases only its focus trap.
onScopeDispose(() => props.detailOpenChange?.(false))
</script>

<template>
  <div class="settings-form settings-form__card native-settings account-settings">
    <div class="settings-form__heading">
      <h4>{{ props.title ?? '平台账号' }}</h4>
      <p class="settings-form__hint">
        {{ props.description ?? '按需添加账号，各账号独立保存登录状态。' }}
      </p>
    </div>

    <p v-if="!props.connected" class="native-settings__empty" role="status">
      请先在「服务端连接」中连接本机或云端 Rust 后端服务，连接后即可管理音乐平台账号与扫码登录。
    </p>

    <template v-else>
      <p
        v-if="settings.error.value && !settings.detailOpen.value"
        class="settings-form__error"
        role="alert"
      >
        {{ settings.error.value }}
      </p>
      <p v-if="settings.checkSummary.value" class="settings-form__hint" role="status">
        {{ settings.checkSummary.value }}
      </p>

      <div class="native-settings__entries" aria-label="账号平台">
        <button
          v-for="platform in platformRows"
          :key="platform.id"
          class="native-settings__entry"
          type="button"
          :disabled="settings.busy.value"
          aria-haspopup="dialog"
          @click="settings.selectPlatform(platform.id)"
        >
          <AppIcon name="music" />
          <span>
            <strong>{{ platform.name }}</strong>
            <small>{{ platform.summary }}</small>
          </span>
          <AppIcon name="arrow-right" :size="18" />
        </button>
      </div>

      <div class="settings-form__footer account-settings__toolbar">
        <button
          v-if="settings.checking.value"
          class="native-settings__button"
          type="button"
          @click="settings.cancelChecks"
        >
          取消检测
        </button>
        <button
          class="native-settings__button"
          type="button"
          :disabled="busy || !hasEnabledAccounts"
          @click="settings.checkAll"
        >
          <AppIcon name="refresh" :size="16" />{{
            settings.checking.value ? '检测中…' : '一键检测'
          }}
        </button>
        <button
          class="settings-form__save"
          type="button"
          :disabled="busy || !settings.platforms.length"
          aria-haspopup="dialog"
          @click="settings.startAdd()"
        >
          <AppIcon name="plus" :size="16" />添加账号
        </button>
      </div>
    </template>
  </div>
</template>

<style scoped>
.account-settings {
  gap: var(--am-space-4);
}
</style>
