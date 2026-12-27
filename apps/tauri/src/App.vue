<script setup lang="ts">
import MusicSourceWorkbench from '@any-music/music-workbench/components/music-sources/MusicSourceWorkbench.vue'
import type { BackendAccountPlatformId } from '@any-music/service-client'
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
  provideBackNavigation,
  provideTrackAccountName,
  type SettingsSectionId,
} from '@any-music/ui'
import { computed, onMounted, onUnmounted, shallowRef, useTemplateRef, watch } from 'vue'

import AccountPageDialog from './components/accounts/AccountPageDialog.vue'
import AccountSettingsOverlay from './components/accounts/AccountSettingsOverlay.vue'
import AccountSettingsPanel from './components/accounts/AccountSettingsPanel.vue'
import AccountSwitchDialog from './components/accounts/AccountSwitchDialog.vue'
import ProxySettingsPanel from './components/accounts/ProxySettingsPanel.vue'
import DownloadDirectorySettings from './components/downloads/DownloadDirectorySettings.vue'
import CatalogWebviewViewport from './components/music-sources/CatalogWebviewViewport.vue'
import { accountStatus } from './features/accounts/account-presentation'
import type { AccountPlatform } from './features/accounts/source-authentication'
import { useAccountSettings } from './features/accounts/use-account-settings'
import { useAccountSwitcher } from './features/accounts/use-account-switcher'
import { getBuiltInSourceDirectory } from './features/music-sources/built-in-source-directory'
import {
  accountRuntime,
  getNativeRuntimeCapabilities,
  tauriBackendSession,
} from './platform/configure-tauri-workbench'
import { useAndroidBackNavigation } from './platform/use-android-back-navigation'

const nativeCapabilities = getNativeRuntimeCapabilities()
const backNavigation =
  nativeCapabilities.platform === 'android' ? provideBackNavigation() : undefined
const exitNotice = useAndroidBackNavigation(backNavigation)
const hasAccountTransport = nativeCapabilities.accountTransport === 'provided'
const backendConnected = computed(() => Boolean(tauriBackendSession?.isConnected.value))
const backendStartupAlert = computed(() => tauriBackendSession?.startupAlert?.value)
const backendBusy = computed(() => Boolean(tauriBackendSession?.busy?.value))
const backendSyncErrorToast = useBackendSyncErrorToast(tauriBackendSession)
const directory = getBuiltInSourceDirectory(nativeCapabilities.form)
const webviewSources = new Set<string>(
  directory.flatMap((source) =>
    'catalogWebview' in source && source.catalogWebview ? [source.descriptor.id] : [],
  ),
)
const builtInPlatforms = directory.map(({ descriptor }) => ({
  id: descriptor.id,
  name: descriptor.name,
}))
const nativeManagedPlatforms = computed<readonly AccountPlatform[]>(() => [
  ...(backendConnected.value
    ? builtInPlatforms.filter((platform) => platform.id === 'douyin')
    : builtInPlatforms),
  ...accountRuntime.sourcePlatforms.value,
])
const sourcePlatforms = computed<readonly AccountPlatform[]>(() => [
  ...builtInPlatforms,
  ...accountRuntime.sourcePlatforms.value,
])
const settings = useAccountSettings(accountRuntime, nativeManagedPlatforms)
const backendAccountSettings = tauriBackendSession
  ? useBackendAccountSettings(tauriBackendSession.accountRuntime)
  : undefined
provideTrackAccountName(
  (track) =>
    tauriBackendSession?.accountRuntime.getTrackAccountName(track) ??
    accountRuntime.getTrackAccountName(track),
)
const switcher = useAccountSwitcher(accountRuntime, () =>
  sourcePlatforms.value.map((platform) => platform.id),
)
const backendSwitchPlatformId = shallowRef<BackendAccountPlatformId | null>(null)
const backendSwitchBusy = shallowRef(false)
const backendSwitchError = shallowRef('')

function isBackendPlatform(id: string): id is BackendAccountPlatformId {
  return id === 'bilibili' || id === 'netease'
}

const switcherPlatformName = computed(() =>
  switcher.platformId.value === null ? null : settings.platformLabel(switcher.platformId.value),
)
const anyAccountDetailOpen = computed(
  () => settings.detailOpen.value || Boolean(backendAccountSettings?.detailOpen.value),
)
const workbench = useTemplateRef('workbench')

const missingAccountSources = computed(() =>
  sourcePlatforms.value
    .filter((source) => {
      if (backendConnected.value && isBackendPlatform(source.id)) {
        return !tauriBackendSession.accountRuntime.accounts.value.some(
          (account) => account.platformId === source.id && account.enabled && !account.pending,
        )
      }
      return !accountRuntime.snapshot.value.accounts.some(
        (account) => account.platformId === source.id,
      )
    })
    .map((source) => source.pluginId ?? source.id),
)

const accountStatuses = computed(() => ({
  ...Object.fromEntries(
    accountRuntime.snapshot.value.accounts.map((account) => [account.id, accountStatus(account)]),
  ),
  ...Object.fromEntries(
    (tauriBackendSession?.accountRuntime.accounts.value ?? []).map((account) => [
      account.id,
      backendAccountStatusText(account),
    ]),
  ),
}))

const accountSelectionLabels = computed(() =>
  Object.fromEntries(
    sourcePlatforms.value.map((source) => {
      if (backendConnected.value && isBackendPlatform(source.id)) {
        return [
          source.pluginId ?? source.id,
          tauriBackendSession.accountRuntime.getSelectedAccountName(source.id) ?? '无可用账号',
        ]
      }
      return [
        source.pluginId ?? source.id,
        accountRuntime.getSelectedAccountName(source.id) ?? '无可用账号',
      ]
    }),
  ),
)

const accountSummary = computed(() => {
  if (!backendConnected.value || !tauriBackendSession) return settings.accountSummary.value
  const backendReady = tauriBackendSession.accountRuntime.accounts.value.filter(
    (account) => account.enabled && !account.pending && account.status === 'ready',
  ).length
  return `后端 ${backendReady} 个已登录 · ${settings.accountSummary.value}`
})

const networkSummary = computed(() => {
  const backendStatus = tauriBackendSession?.networkSummary.value
  return backendStatus
    ? `${backendStatus} · ${settings.networkSummary.value}`
    : settings.networkSummary.value
})

watch(settings.open, (open) => {
  if (open) {
    workbench.value?.openSettings('accounts')
    void accountRuntime.refreshSourcePlatforms().catch(() => {})
  }
})
watch(settings.detailOpen, (open, wasOpen) => {
  if (wasOpen && !open) void workbench.value?.refreshSession()
})
if (backendAccountSettings) {
  watch(backendAccountSettings.detailOpen, (open, wasOpen) => {
    if (wasOpen && !open) void workbench.value?.refreshSession()
  })
}

function handleBackendLoginEvent(event: Event): void {
  const detail = (event as CustomEvent<string>).detail
  if (!backendAccountSettings || !isBackendPlatform(detail)) return
  const requestedId = tauriBackendSession.accountRuntime.selectedAccountIds.value[detail]
  const account =
    tauriBackendSession.accountRuntime.accounts.value.find(
      (item) =>
        item.platformId === detail && item.id === requestedId && item.enabled && !item.pending,
    ) ??
    tauriBackendSession.accountRuntime.accounts.value.find(
      (item) => item.platformId === detail && item.enabled && !item.pending,
    )
  if (account) backendAccountSettings.selectLogin(account)
  else backendAccountSettings.startAdd(detail, { standalone: true })
}

onMounted(() => {
  window.addEventListener('any-music:open-backend-account-login', handleBackendLoginEvent)
})

onUnmounted(() => {
  window.removeEventListener('any-music:open-backend-account-login', handleBackendLoginEvent)
})

function handleSettingsClosed() {
  const hadAccountDialog =
    settings.detailOpen.value || Boolean(backendAccountSettings?.detailOpen.value)
  settings.close()
  backendAccountSettings?.close()
  if (!hadAccountDialog) void workbench.value?.refreshSession()
}
function manageAccounts(openSettings: (section: 'accounts') => void) {
  switcher.close()
  openSettings('accounts')
}
function selectSourceAccount(sourceId: string) {
  if (backendConnected.value && isBackendPlatform(sourceId)) {
    backendSwitchError.value = ''
    backendSwitchPlatformId.value = sourceId
    return
  }
  void switcher.open(
    sourcePlatforms.value.find((source) => source.pluginId === sourceId)?.id ?? sourceId,
  )
}
function addSourceAccount(sourceId: string) {
  if (backendConnected.value && backendAccountSettings && isBackendPlatform(sourceId)) {
    backendAccountSettings.startAdd(sourceId, { standalone: true })
    return
  }
  const platformId =
    sourcePlatforms.value.find((source) => source.pluginId === sourceId)?.id ?? sourceId
  settings.startAdd(platformId, { standalone: true })
}
function handleChooseBackendAccount(accountId: string, refreshSession: () => Promise<void>) {
  if (!backendSwitchPlatformId.value || !tauriBackendSession) return
  tauriBackendSession.accountRuntime.selectAccount(backendSwitchPlatformId.value, accountId)
  backendSwitchPlatformId.value = null
  void refreshSession()
}
async function handleRefreshBackendSwitcher(refreshSession: () => Promise<void>) {
  if (!tauriBackendSession || backendSwitchBusy.value) return
  backendSwitchBusy.value = true
  backendSwitchError.value = ''
  try {
    await tauriBackendSession.accountRuntime.refresh()
    await refreshSession()
  } catch (cause) {
    backendSwitchError.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    backendSwitchBusy.value = false
  }
}
function handleRetryBackend(): void {
  void tauriBackendSession?.connect?.()
}
function handleOpenBackendSettings(
  openSettings: (section?: SettingsSectionId | null) => void,
): void {
  tauriBackendSession?.dismissStartupAlert?.()
  openSettings('proxy')
}
function handleDismissBackendAlert(): void {
  tauriBackendSession?.dismissStartupAlert?.()
}
</script>
<template>
  <div class="native-app am-root">
    <main class="native-content">
      <MusicSourceWorkbench
        ref="workbench"
        presentation="embedded"
        :account-switching="
          hasAccountTransport || backendConnected
            ? sourcePlatforms.map((platform) => platform.pluginId ?? platform.id)
            : []
        "
        :account-selection-labels="accountSelectionLabels"
        :account-statuses="accountStatuses"
        :account-missing="hasAccountTransport || backendConnected ? missingAccountSources : []"
        :account-dialog-open="
          switcher.platformId.value !== null ||
          settings.detailOpen.value ||
          backendSwitchPlatformId !== null ||
          Boolean(backendAccountSettings?.detailOpen.value)
        "
        :account-summary="accountSummary"
        :network-summary="networkSummary"
        network-title="服务端连接与代理"
        network-description="连接统一 Rust 后端服务（本机或公网），并管理抖音原生 WebView2 代理。"
        @select-account="selectSourceAccount"
        @add-account="addSourceAccount"
        @settings-closed="handleSettingsClosed"
      >
        <template v-if="nativeCapabilities.form === 'desktop'" #catalog-viewport="context">
          <CatalogWebviewViewport
            v-if="
              webviewSources.has(context.drawer.pluginId) &&
              context.drawer.kind === 'search' &&
              context.drawer.account?.id &&
              context.drawer.isSourceEnabled &&
              context.drawer.hasMore &&
              !context.drawer.paginationLocked
            "
            :key="`${context.drawer.id}:${context.drawer.account.id}:${context.drawer.refreshRevision ?? 0}`"
            v-bind="context"
            :account-id="context.drawer.account.id"
          />
        </template>
        <template #account-settings="context">
          <div class="tauri-account-sections">
            <BackendAccountSettingsPanel
              v-if="backendAccountSettings && backendConnected"
              :settings="backendAccountSettings"
              :connected="backendConnected"
              title="后端托管账号"
              description="哔哩哔哩与网易云音乐账号由统一 Rust 后端加密托管，跨端自动同步。"
              :detail-open-change="() => context.detailOpenChange(anyAccountDetailOpen)"
            />
            <AccountSettingsPanel
              v-if="hasAccountTransport"
              :settings="settings"
              :detail-open-change="() => context.detailOpenChange(anyAccountDetailOpen)"
            />
            <p v-else-if="!backendConnected" role="status">
              此运行端暂不支持来源登录与请求，已保存的资料仍可管理。
            </p>
          </div>
        </template>
        <template #network-settings>
          <div class="tauri-network-sections">
            <BackendConnectionPanel
              v-if="tauriBackendSession"
              :session="tauriBackendSession"
              hint="连接本机（http://127.0.0.1:8787）或公网 Rust 后端后，资料库、歌单、标签、哔哩哔哩与网易云音乐均由后端统一托管；抖音保留原生 WebView2。"
            />
            <ProxySettingsPanel
              v-if="hasAccountTransport && nativeCapabilities.accountProxy === 'provided'"
              :proxies="settings.snapshot.value.proxies"
              :accounts="settings.snapshot.value.accounts"
              :busy="settings.busy.value"
              :error="settings.error.value"
              @add="settings.addProxy"
              @remove="settings.removeProxy"
            />
          </div>
        </template>
        <template #download-settings>
          <DownloadDirectorySettings
            v-if="nativeCapabilities.nativeSave === 'provided'"
            :platform="nativeCapabilities.platform"
          />
          <p v-else role="status">此运行端暂不支持下载目录选择与文件保存。</p>
        </template>
        <template #account-overlays="{ refreshSession, openSettings, ...context }">
          <AccountSettingsOverlay
            v-if="hasAccountTransport"
            :settings="settings"
            v-bind="context"
          />
          <BackendAccountSettingsOverlay
            v-if="backendAccountSettings"
            :settings="backendAccountSettings"
            v-bind="context"
          />
          <BackendAccountSwitchDialog
            v-if="tauriBackendSession"
            :platform-id="backendSwitchPlatformId"
            :accounts="tauriBackendSession.accountRuntime.accounts.value"
            :selected-id="
              backendSwitchPlatformId
                ? tauriBackendSession.accountRuntime.selectedAccountIds.value[
                    backendSwitchPlatformId
                  ]
                : undefined
            "
            :busy="backendSwitchBusy"
            :error="backendSwitchError"
            @close="backendSwitchPlatformId = null"
            @select="handleChooseBackendAccount($event, refreshSession)"
            @refresh="handleRefreshBackendSwitcher(refreshSession)"
            @manage="
              () => {
                backendSwitchPlatformId = null
                openSettings('accounts')
              }
            "
          />
          <BackendStartupAlertToast
            v-if="tauriBackendSession"
            :alert="backendStartupAlert"
            :busy="backendBusy"
            @retry="handleRetryBackend"
            @open-settings="handleOpenBackendSettings(openSettings)"
            @dismiss="handleDismissBackendAlert"
          />
          <AppToast :message="exitNotice.message.value" tone="info" />
          <AppToast
            v-if="!backendStartupAlert && !exitNotice.message.value"
            :message="backendSyncErrorToast.message.value"
            tone="error"
            @pause-change="backendSyncErrorToast.setPaused"
          />
          <AppToast
            v-if="!backendStartupAlert && !backendSyncErrorToast.message.value"
            :message="settings.removeNotice.message.value"
            tone="error"
            @pause-change="settings.removeNotice.setPaused"
          />
          <AppToast
            v-if="
              backendAccountSettings &&
              !backendStartupAlert &&
              !backendSyncErrorToast.message.value &&
              !settings.removeNotice.message.value
            "
            :message="backendAccountSettings.removeNotice.message.value"
            tone="error"
            @pause-change="backendAccountSettings.removeNotice.setPaused"
          />
          <AccountSwitchDialog
            :platform-name="switcherPlatformName"
            :accounts="switcher.accounts.value"
            :user-names="accountRuntime.sessionUserNames.value"
            :proxies="settings.snapshot.value.proxies"
            :selected-id="switcher.selectedId.value"
            :busy="switcher.busy.value"
            :error="switcher.error.value"
            @select="switcher.select($event, refreshSession)"
            @close="switcher.close"
            @refresh="switcher.refresh(refreshSession)"
            @manage="manageAccounts(openSettings)"
          />
          <!-- Last, so official login/verification pages stay above settings dialogs. -->
          <AccountPageDialog v-if="hasAccountTransport" :overlay-target="context.overlayTarget" />
        </template>
      </MusicSourceWorkbench>
    </main>
  </div>
</template>

<style scoped>
.tauri-account-sections,
.tauri-network-sections {
  display: grid;
  gap: var(--am-space-5);
}
</style>
