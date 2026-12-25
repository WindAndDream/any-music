<script setup lang="ts">
import MusicSourceWorkbench from '@any-music/music-workbench/components/music-sources/MusicSourceWorkbench.vue'
import { AppToast, useToastNotice } from '@any-music/ui'
import { onMounted, useTemplateRef, watch } from 'vue'

import ServerConnectionPanel from './features/server-connection/ServerConnectionPanel.vue'
import type { WebSessionStore } from './platform/session-store'

const { session, autoOpenConnection = false } = defineProps<{
  session: WebSessionStore
  autoOpenConnection?: boolean
}>()

const workbench = useTemplateRef('workbench')
const infoToast = useToastNotice()

watch(
  () => session.noticeMessage.value,
  (message) => {
    if (message) infoToast.show(message)
  },
  { immediate: true },
)

onMounted(() => {
  if (
    autoOpenConnection &&
    session.runtimeMode === 'remote-service' &&
    !session.isConnected.value
  ) {
    workbench.value?.openSettings('proxy')
  }
})
</script>

<template>
  <MusicSourceWorkbench
    ref="workbench"
    presentation="embedded"
    :network-summary="session.networkSummary.value"
    network-title="服务端连接"
    network-description="连接本机 SQLite 或自托管 Any Music 服务，管理资料库同步与一次性本地导入。"
  >
    <template #network-settings>
      <ServerConnectionPanel :session="session" />
    </template>
    <template #account-overlays>
      <AppToast :message="session.syncErrorMessage.value" tone="error" />
      <AppToast
        v-if="!session.syncErrorMessage.value"
        :message="infoToast.message.value"
        tone="info"
        @pause-change="infoToast.setPaused"
      />
    </template>
  </MusicSourceWorkbench>
</template>
