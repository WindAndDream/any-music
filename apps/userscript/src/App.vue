<script setup lang="ts">
import MusicSourceWorkbench from '@any-music/music-workbench/components/music-sources/MusicSourceWorkbench.vue'
import {
  BACKEND_SOURCE_PLATFORMS,
  type BackendAccountPlatformId,
  type BackendSessionStore,
} from '@any-music/service-client'
import {
  BackendAccountSettingsOverlay,
  BackendAccountSettingsPanel,
  BackendAccountSwitchDialog,
  BackendConnectionPanel,
  BackendStartupAlertToast,
  backendAccountStatusText,
  useBackendAccountSettings,
  useBackendSyncErrorToast,
} from '@any-music/service-client/vue'
import {
  AppToast,
  provideTrackAccountName,
  useToastNotice,
  type SettingsSectionId,
} from '@any-music/ui'
import { computed, onMounted, onUnmounted, shallowRef, useTemplateRef, watch } from 'vue'

const { session, autoOpenConnection = false } = defineProps<{
  session: BackendSessionStore
  autoOpenConnection?: boolean
}>()

const workbench = useTemplateRef('workbench')
const infoToast = useToastNotice()
const syncErrorToast = useBackendSyncErrorToast(session)
const accountSettings = useBackendAccountSettings(session.accountRuntime)
const switchPlatformId = shallowRef<BackendAccountPlatformId | null>(null)
const switchBusy = shallowRef(false)
const switchError = shallowRef('')

provideTrackAccountName(session.accountRuntime.getTrackAccountName)

const platformIds = BACKEND_SOURCE_PLATFORMS.map((platform) => platform.id)

const accountSelectionLabels = computed(() =>
  Object.fromEntries(
    platformIds.map((id) => [
      id,
      session.accountRuntime.getSelectedAccountName(id) ?? '无可用账号',
    ]),
  ),
)

const missingAccountSources = computed(() =>
  platformIds.filter(
    (id) =>
      !session.accountRuntime.accounts.value.some(
        (account) => account.platformId === id && account.enabled && !account.pending,
      ),
  ),
)

const accountStatuses = computed(() =>
  Object.fromEntries(
    session.accountRuntime.accounts.value.map((account) => [
      account.id,
      backendAccountStatusText(account),
    ]),
  ),
)

const accountSummary = computed(() => {
  if (!session.isConnected.value) return '需先连接后端服务'
  const count = session.accountRuntime.accounts.value.filter(
    (account) => account.enabled && !account.pending,
  ).length
  return `已启用 ${count} 个账号`
})

watch(
  () => session.noticeMessage.value,
  (message) => {
    if (message) infoToast.show(message)
  },
  { immediate: true },
)

watch(accountSettings.detailOpen, (open, wasOpen) => {
  if (wasOpen && !open) void workbench.value?.refreshSession()
})

function isBackendPlatform(id: string): id is BackendAccountPlatformId {
  return id === 'bilibili' || id === 'netease'
}

function handleOpenLoginEvent(event: Event): void {
  const detail = (event as CustomEvent<string>).detail
  if (!isBackendPlatform(detail)) return
  if (!session.isConnected.value) {
    workbench.value?.openSettings('proxy')
    return
  }
  const requestedId = session.accountRuntime.selectedAccountIds.value[detail]
  const account =
    session.accountRuntime.accounts.value.find(
      (item) =>
        item.platformId === detail && item.id === requestedId && item.enabled && !item.pending,
    ) ??
    session.accountRuntime.accounts.value.find(
      (item) => item.platformId === detail && item.enabled && !item.pending,
    )
  if (account) accountSettings.selectLogin(account)
  else accountSettings.startAdd(detail, { standalone: true })
}

onMounted(() => {
  window.addEventListener('any-music:open-backend-account-login', handleOpenLoginEvent)
  if (autoOpenConnection && !session.isConnected.value) {
    workbench.value?.openSettings('proxy')
  }
})

onUnmounted(() => {
  window.removeEventListener('any-music:open-backend-account-login', handleOpenLoginEvent)
})

function handleSettingsClosed(): void {
  const hadAccountDialog = accountSettings.detailOpen.value
  accountSettings.close()
  if (!hadAccountDialog) void workbench.value?.refreshSession()
}

function handleSelectAccount(sourceId: string): void {
  if (!session.isConnected.value) {
    workbench.value?.openSettings('proxy')
    return
  }
  if (isBackendPlatform(sourceId)) {
    switchError.value = ''
    switchPlatformId.value = sourceId
  }
}

function handleAddAccount(sourceId: string): void {
  if (!session.isConnected.value) {
    workbench.value?.openSettings('proxy')
    return
  }
  if (isBackendPlatform(sourceId)) {
    accountSettings.startAdd(sourceId, { standalone: true })
  }
}

function handleChooseAccount(accountId: string, refreshSession: () => Promise<void>): void {
  if (!switchPlatformId.value) return
  session.accountRuntime.selectAccount(switchPlatformId.value, accountId)
  switchPlatformId.value = null
  void refreshSession()
}

async function handleRefreshSwitcher(refreshSession: () => Promise<void>): Promise<void> {
  if (switchBusy.value) return
  switchBusy.value = true
  switchError.value = ''
  try {
    await session.accountRuntime.refresh()
    await refreshSession()
  } catch (cause) {
    switchError.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    switchBusy.value = false
  }
}

function handleRetryBackend(): void {
  void session.connect()
}

function handleOpenBackendSettings(
  openSettings: (section?: SettingsSectionId | null) => void,
): void {
  session.dismissStartupAlert()
  openSettings('proxy')
}
</script>

<template>
  <MusicSourceWorkbench
    ref="workbench"
    :account-switching="platformIds"
    :account-selection-labels="accountSelectionLabels"
    :account-statuses="accountStatuses"
    :account-missing="missingAccountSources"
    :account-dialog-open="switchPlatformId !== null || accountSettings.detailOpen.value"
    :account-summary="accountSummary"
    :network-summary="session.networkSummary.value"
    network-title="服务端连接"
    network-description="配置本地（http://127.0.0.1:8787）或公网云端 Rust 后端服务地址，通过 Tampermonkey 跨域通道访问。"
    @select-account="handleSelectAccount"
    @add-account="handleAddAccount"
    @settings-closed="handleSettingsClosed"
  >
    <template #account-settings="context">
      <BackendAccountSettingsPanel
        :settings="accountSettings"
        :connected="session.isConnected.value"
        :detail-open-change="context.detailOpenChange"
      />
    </template>
    <template #network-settings>
      <BackendConnectionPanel
        :session="session"
        hint="支持本机 Rust 后端（http://127.0.0.1:8787）或公网 HTTPS 后端；首次连接新域名时请在 Tampermonkey 弹窗中允许跨域访问。"
      />
    </template>
    <template #account-overlays="{ refreshSession, openSettings, ...context }">
      <BackendAccountSettingsOverlay :settings="accountSettings" v-bind="context" />
      <BackendAccountSwitchDialog
        :platform-id="switchPlatformId"
        :accounts="session.accountRuntime.accounts.value"
        :selected-id="
          switchPlatformId
            ? session.accountRuntime.selectedAccountIds.value[switchPlatformId]
            : undefined
        "
        :busy="switchBusy"
        :error="switchError"
        @close="switchPlatformId = null"
        @select="handleChooseAccount($event, refreshSession)"
        @refresh="handleRefreshSwitcher(refreshSession)"
        @manage="
          () => {
            switchPlatformId = null
            openSettings('accounts')
          }
        "
      />
      <BackendStartupAlertToast
        :alert="session.startupAlert.value"
        :busy="session.busy.value"
        @retry="handleRetryBackend"
        @open-settings="handleOpenBackendSettings(openSettings)"
        @dismiss="session.dismissStartupAlert()"
      />
      <AppToast
        :message="syncErrorToast.message.value"
        tone="error"
        @pause-change="syncErrorToast.setPaused"
      />
      <AppToast
        v-if="!session.startupAlert.value && !syncErrorToast.message.value"
        :message="accountSettings.removeNotice.message.value"
        tone="error"
        @pause-change="accountSettings.removeNotice.setPaused"
      />
      <AppToast
        v-if="
          !session.startupAlert.value &&
          !syncErrorToast.message.value &&
          !accountSettings.removeNotice.message.value
        "
        :message="infoToast.message.value"
        tone="info"
        @pause-change="infoToast.setPaused"
      />
    </template>
  </MusicSourceWorkbench>
</template>
