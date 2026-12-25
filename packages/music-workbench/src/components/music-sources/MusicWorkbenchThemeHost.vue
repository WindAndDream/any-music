<script setup lang="ts">
import { ThemeHost, ThemeHostSurface } from '@any-music/plugin-ui-vue/trusted'
import { SessionBadge, createAsyncFeatureComponent } from '@any-music/ui'
import type { SettingsDetailContext, SettingsSectionId } from '@any-music/ui'
import CatalogRequestAccount from '@any-music/ui/components/music-sources/CatalogRequestAccount.vue'
import ModuleRecoveryPanel from '@any-music/ui/components/plugins/ModuleRecoveryPanel.vue'
import ResourceCacheHelpButton from '@any-music/ui/components/settings/ResourceCacheHelpButton.vue'
import ResourceCacheSettings from '@any-music/ui/components/settings/ResourceCacheSettings.vue'
import type { CatalogViewportContext, UiThemeFeatureMap } from '@any-music/ui/theme'
import { computed, onMounted, useTemplateRef } from 'vue'

import { useResourceCacheSettings } from '../../features/settings/use-resource-cache-settings'
import { createWorkbenchThemeFeatures } from '../../features/workbench/create-workbench-theme-features'
import type {
  WorkbenchController,
  WorkbenchProps,
} from '../../features/workbench/use-workbench-controller'
import { getWorkbenchRuntime } from '../../runtime/workbench-runtime'
import NetworkProxySettingsForm from '../settings/NetworkProxySettingsForm.vue'

const props = defineProps<WorkbenchProps & { controller: WorkbenchController }>()
const emit = defineEmits<{
  selectAccount: [platformId: string]
  addAccount: [platformId: string]
}>()
defineSlots<{
  'catalog-viewport'?: (
    context: CatalogViewportContext & {
      feature: UiThemeFeatureMap['catalog']
      colorScheme: 'light' | 'dark'
      density: string
      suspended: boolean
    },
  ) => unknown
  'download-settings'?: () => unknown
  'network-settings'?: () => unknown
  'account-settings'?: (context: SettingsDetailContext) => unknown
  'account-overlays'?: (context: {
    refreshSession: () => Promise<void>
    openSettings: (section?: SettingsSectionId | null) => void
    isMobileLayout: boolean
    overlayTarget?: HTMLElement | null
    suspended: boolean
  }) => unknown
}>()
const c = props.controller
const features = createWorkbenchThemeFeatures(c, props)
const runtime = getWorkbenchRuntime()
const cacheSettings = useResourceCacheSettings(
  runtime.resourceCache,
  c.confirmationDialog.confirm,
  () => c.isGlobalSettingsOpen.value && c.initialSettingsSection.value === 'cache',
)
const host = useTemplateRef('host')
const recovery = computed(() => c.modules.needsRecovery.value || c.uiTheme.needsRecovery.value)
const ExternalSourceSettings = createAsyncFeatureComponent(
  () => import('../settings/ExternalSourceSettings.vue'),
)
onMounted(() => {
  c.themeSurface.value = host.value?.getResourceRoot()
})
function drawer(id: string) {
  return c.workspace.drawers.value.find((entry) => entry.id === id)
}
function sourceRequiresSession(pluginId: string | undefined): boolean {
  if (!pluginId) return false
  const plugin = c.registry.getPlugin(pluginId)
  return plugin ? plugin.descriptor.capabilities.session : true
}
function showSourceIdentity(sourceId: string): boolean {
  if (props.accountSwitching?.includes(sourceId) || props.accountMissing?.includes(sourceId)) {
    return true
  }
  if (!sourceRequiresSession(sourceId)) return false
  return c.session.session.value.status !== 'not-required'
}
function showRequestAccount(drawerId: string | undefined): boolean {
  if (!drawerId) return false
  const entry = drawer(drawerId)
  if (!entry || !sourceRequiresSession(entry.pluginId)) return false
  return c.session.getKnownSession(entry.pluginId)?.status !== 'not-required'
}
const hasSourceIdentity = computed(() =>
  showSourceIdentity(c.registry.activePlugin.value.descriptor.id),
)
const hasRequestAccount = computed(() => showRequestAccount(c.displayedCatalogDrawer.value?.id))
</script>

<template>
  <ThemeHost
    ref="host"
    :snapshot="c.uiTheme.current.value"
    :features="features"
    :form="runtime.modules?.form ?? 'desktop'"
    :needs-recovery="recovery"
    :protected-css="runtime.protectedStyles"
    @failure="c.uiTheme.reportRenderFailure"
  >
    <template v-if="$slots['catalog-viewport']" #catalog-viewport="context">
      <slot
        name="catalog-viewport"
        v-bind="context"
        :feature="features.catalog"
        :color-scheme="features.shell.state.resolvedTheme ?? 'light'"
        :density="c.uiTheme.current.value.settings.density"
        :suspended="
          Boolean(context.suspended) ||
          c.isExternalOverlayOpen.value ||
          features.overlays.state.active !== null ||
          c.displayedCatalogDrawer.value?.id !== context.drawer.id
        "
      />
    </template>
    <template v-if="$slots['account-settings']" #account-settings="context"
      ><slot name="account-settings" v-bind="context"
    /></template>
    <template #network-settings>
      <slot name="network-settings"
        ><NetworkProxySettingsForm
          :form="c.networkProxyForm"
          :settings="c.workspace.proxySettings.value"
          @save="c.setProxySettings"
      /></slot>
    </template>
    <template v-if="$slots['download-settings']" #download-settings
      ><slot name="download-settings"
    /></template>
    <template v-if="runtime.resourceCache" #cache-settings="context">
      <ResourceCacheHelpButton
        v-if="context.placement === 'header'"
        :overlay-target="context.overlayTarget"
        :suspended="context.suspended"
        :can-choose-directory="cacheSettings.snapshot.value?.canChooseDirectory"
        :description="cacheSettings.snapshot.value?.description"
        @detail-open-change="context.detailOpenChange"
      />
      <ResourceCacheSettings
        v-else
        :snapshot="cacheSettings.snapshot.value"
        v-model:capacity-mib="cacheSettings.capacityMib.value"
        v-model:memory-capacity-mib="cacheSettings.memoryCapacityMib.value"
        :busy="cacheSettings.busy.value"
        :error="cacheSettings.error.value"
        :notice="cacheSettings.notice.value"
        @refresh="cacheSettings.refresh"
        @save="cacheSettings.save"
        @save-memory="cacheSettings.saveMemory"
        @clear="cacheSettings.clear"
        @choose-directory="cacheSettings.chooseDirectory(false)"
        @reset-directory="cacheSettings.chooseDirectory(true)"
      />
    </template>
    <template v-if="c.pluginCenter.authority.value && c.nativePluginPort" #external-source-settings>
      <ExternalSourceSettings
        :port="c.nativePluginPort"
        :authority="c.pluginCenter.authority.value"
        :tracks="c.library.records.value.map(({ track }) => ({ id: track.id, title: track.title }))"
      />
    </template>
    <template v-if="hasSourceIdentity" #source-identity="{ sourceId }">
      <SessionBadge
        v-if="showSourceIdentity(sourceId)"
        :session="c.session.session.value"
        :refreshing="c.session.isRefreshing.value"
        :account-label="props.accountSelectionLabels?.[sourceId]"
        :switchable="props.accountSwitching?.includes(sourceId)"
        :account-missing="props.accountMissing?.includes(sourceId)"
        @select-account="emit('selectAccount', sourceId)"
        @add-account="emit('addAccount', sourceId)"
        @login="c.session.openLogin"
        @refresh="c.session.refresh"
      />
    </template>
    <template v-if="hasRequestAccount" #request-account="{ drawerId }"
      ><CatalogRequestAccount
        v-if="showRequestAccount(drawerId)"
        :account="drawer(drawerId)?.account"
        :loading="drawer(drawerId)?.isLoading"
    /></template>
    <template #protected>
      <ThemeHostSurface
        v-slot="{ overlayTarget }"
        :css="runtime.protectedStyles"
        :theme="c.resolvedTheme.value"
      >
        <slot
          name="account-overlays"
          :refresh-session="c.session.refresh"
          :open-settings="c.openGlobalSettings"
          :is-mobile-layout="c.isMobileViewport.value"
          :overlay-target="overlayTarget"
          :suspended="c.isConfirmationDialogOpen.value"
        />
      </ThemeHostSurface>
    </template>
    <template #recovery>
      <ThemeHostSurface :css="runtime.protectedStyles" :theme="c.resolvedTheme.value">
        <ModuleRecoveryPanel
          :busy="c.modules.busy.value"
          :has-failure="Boolean(c.modules.failure.value)"
          @retry="c.modules.retry"
          @safe-start="c.modules.safeStart"
          @restore-default-theme="c.modules.restoreDefaultTheme"
        />
      </ThemeHostSurface>
    </template>
  </ThemeHost>
</template>
