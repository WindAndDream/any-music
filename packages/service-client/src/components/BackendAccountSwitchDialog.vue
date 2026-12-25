<script setup lang="ts">
import { AppDialog, AppIcon } from '@any-music/ui'
import { computed } from 'vue'

import type { BackendAccountPlatformId, BackendSourceAccount } from '../api/accounts'
import { backendAccountStatusText } from '../platform/use-backend-account-settings'

const props = defineProps<{
  platformId: BackendAccountPlatformId | null
  accounts: readonly BackendSourceAccount[]
  selectedId?: string | null
  busy?: boolean
  error?: string
}>()

const emit = defineEmits<{
  close: []
  select: [accountId: string]
  refresh: []
  manage: []
}>()

const platformName = computed(() =>
  props.platformId === 'bilibili' ? '哔哩哔哩' : props.platformId === 'netease' ? '网易云音乐' : '',
)

const rows = computed(() => {
  if (!props.platformId) return []
  return props.accounts
    .filter((account) => account.platformId === props.platformId && !account.pending)
    .map((account) => {
      const platformUserName = account.platformNickname?.trim() || platformName.value
      return {
        account,
        name: `${platformUserName}（${account.name.trim()}）`,
        status: backendAccountStatusText(account),
      }
    })
})
</script>

<template>
  <AppDialog
    :open="props.platformId !== null"
    :title="`${platformName} · 切换账号`"
    description="选择此平台的默认账号，下次进入时会保留本次选择。"
    size="compact"
    @close="emit('close')"
  >
    <div class="account-switcher" :aria-busy="props.busy">
      <p v-if="props.error" class="settings-form__error" role="alert">{{ props.error }}</p>
      <div class="account-switcher__options" role="group" aria-label="可用账号">
        <button
          v-for="row in rows"
          :key="row.account.id"
          class="account-switcher__option"
          type="button"
          :aria-pressed="props.selectedId === row.account.id"
          :disabled="props.busy || !row.account.enabled || row.account.pending"
          :title="row.name"
          @click="emit('select', row.account.id)"
        >
          <AppIcon name="user" />
          <span>
            <strong>{{ row.name }}</strong>
            <small>{{ row.status }}</small>
          </span>
          <AppIcon v-if="props.selectedId === row.account.id" name="check" />
        </button>
      </div>
      <p v-if="!rows.length" class="settings-form__hint">
        还没有此平台的账号，请在账号管理中添加。
      </p>
      <p class="settings-form__hint">新搜索或导入使用所选账号，已有列表和媒体继续使用原账号。</p>
    </div>
    <template #footer>
      <div class="native-settings">
        <div class="settings-form__footer">
          <button
            class="native-settings__button"
            type="button"
            :disabled="props.busy"
            @click="emit('refresh')"
          >
            <AppIcon name="refresh" :size="16" />刷新状态
          </button>
          <button
            class="settings-form__save"
            type="button"
            :disabled="props.busy"
            @click="emit('manage')"
          >
            管理账号
          </button>
        </div>
      </div>
    </template>
  </AppDialog>
</template>

<style scoped>
.account-switcher,
.account-switcher__options {
  display: grid;
  gap: var(--am-space-3);
}
.account-switcher__option {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--am-space-3);
  min-block-size: 68px;
  padding: var(--am-space-3) var(--am-space-4);
  border: 1px solid var(--am-color-border);
  border-radius: var(--am-radius-card);
  background: var(--am-color-background);
  color: var(--am-color-text);
  font: inherit;
  text-align: start;
  cursor: pointer;
}
.account-switcher__option span {
  display: grid;
  gap: var(--am-space-1);
  overflow-wrap: anywhere;
}
.account-switcher__option small {
  color: var(--am-color-text-secondary);
}
.account-switcher__option[aria-pressed='true'] {
  border-color: var(--am-color-primary);
  background: var(--am-color-surface-hover);
  color: var(--am-color-primary);
}
.account-switcher__option:hover:not(:disabled) {
  background: var(--am-color-surface-hover);
}
.account-switcher__option:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}
.account-switcher__option:focus-visible {
  outline: var(--am-focus-ring);
  outline-offset: var(--am-focus-offset);
}
</style>
