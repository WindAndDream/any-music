<script setup lang="ts">
import { computed, shallowRef } from 'vue'

import type { WebSessionStore } from '../../platform/session-store'

const { session } = defineProps<{
  session: WebSessionStore
}>()

const tokenInput = shallowRef('')

const modeLabel = computed(() => {
  switch (session.runtimeMode) {
    case 'local-service':
      return '本机 SQLite 服务模式'
    case 'remote-service':
      return '远程自托管服务模式'
    default:
      return '纯静态浏览器模式'
  }
})

const modeDescription = computed(() => {
  switch (session.runtimeMode) {
    case 'local-service':
      return '当前连接到本机回环 am-web-service，歌单、曲目、播放历史与界面偏好保存在本机 SQLite 数据库中。'
    case 'remote-service':
      return session.isConnected.value
        ? '已使用内存态访问令牌连接远程服务端。刷新页面或断开连接后会清空令牌与内存镜像。'
        : '请输入由身份提供方签发的访问令牌（仅保存在当前页面内存中，不会写入 localStorage）。'
    default:
      return '当前运行在纯静态页面模式，数据保存在当前浏览器 localStorage（any-music:web:），测试曲目通过浏览器同源访问。'
  }
})

const importSummary = computed(() => {
  const inspection = session.localImport.value
  if (inspection.status !== 'ready') return ''
  const { tracks, playlists, history, customTracks } = inspection.counts
  const parts = [`${tracks} 首曲目`, `${playlists} 个歌单`, `${history} 条播放历史`]
  if (customTracks > 0) parts.push(`${customTracks} 首自定义作品`)
  return `检测到浏览器本地资料库：${parts.join('、')}。`
})

function submitToken(): void {
  const value = tokenInput.value.trim()
  tokenInput.value = ''
  if (!value) return
  void session.connect(value)
}

function handleReconnect(): void {
  void session.connect()
}

function handleReload(): void {
  void session.reloadFromServer()
}

function handleDisconnect(): void {
  tokenInput.value = ''
  session.disconnect()
}

function handleImportLocal(): void {
  void session.importLocalLibrary()
}
</script>

<template>
  <section class="web-server-connection" aria-label="服务端连接设置">
    <div class="web-server-connection__card">
      <div class="web-server-connection__header">
        <strong class="web-server-connection__title">{{ modeLabel }}</strong>
        <span class="web-server-connection__badge" :data-status="session.status.value">
          {{ session.networkSummary.value }}
        </span>
      </div>
      <p class="web-server-connection__desc">{{ modeDescription }}</p>
      <p v-if="session.isConnected.value" class="web-server-connection__meta">
        <span>当前用户：{{ session.profileDisplayName.value ?? '本地用户' }}</span>
        <span v-if="session.libraryRevision.value !== undefined">
          · 资料库版本 r{{ session.libraryRevision.value }}
        </span>
        <span v-if="session.pendingWrites.value > 0">· 正在同步变更…</span>
      </p>

      <form
        v-if="
          session.runtimeMode === 'remote-service' &&
          !session.isConnected.value &&
          session.status.value !== 'connecting'
        "
        class="web-server-connection__form"
        autocomplete="off"
        @submit.prevent="submitToken"
      >
        <label class="web-server-connection__field">
          <span>服务访问令牌</span>
          <input
            v-model="tokenInput"
            class="web-server-connection__input"
            type="password"
            autocomplete="off"
            required
            spellcheck="false"
            placeholder="粘贴 Bearer 访问令牌"
          />
        </label>
        <div class="web-server-connection__actions">
          <button
            class="web-server-connection__btn web-server-connection__btn--primary"
            type="submit"
            :disabled="!tokenInput.trim() || session.busy.value"
          >
            连接服务端
          </button>
        </div>
      </form>

      <div
        v-else-if="session.runtimeMode === 'remote-service'"
        class="web-server-connection__actions"
      >
        <button
          v-if="session.isConnected.value"
          class="web-server-connection__btn"
          type="button"
          :disabled="session.busy.value"
          @click="handleReload"
        >
          重新从服务端加载
        </button>
        <button class="web-server-connection__btn" type="button" @click="handleDisconnect">
          断开连接
        </button>
      </div>

      <div
        v-else-if="session.runtimeMode === 'local-service'"
        class="web-server-connection__actions"
      >
        <button
          v-if="session.isConnected.value"
          class="web-server-connection__btn"
          type="button"
          :disabled="session.busy.value"
          @click="handleReload"
        >
          重新从服务端加载
        </button>
        <button
          v-else
          class="web-server-connection__btn web-server-connection__btn--primary"
          type="button"
          :disabled="session.busy.value"
          @click="handleReconnect"
        >
          重新连接本机服务
        </button>
      </div>

      <p v-if="session.syncErrorMessage.value" class="web-server-connection__alert" role="alert">
        <span>{{ session.syncErrorMessage.value }}</span>
        <button
          v-if="session.isConflicted.value && session.isConnected.value"
          class="web-server-connection__btn"
          type="button"
          :disabled="session.busy.value"
          @click="handleReload"
        >
          刷新服务端数据
        </button>
      </p>

      <p v-if="session.noticeMessage.value" class="web-server-connection__status" role="status">
        {{ session.noticeMessage.value }}
      </p>
    </div>

    <div
      v-if="session.isConnected.value && session.localImport.value.status !== 'absent'"
      class="web-server-connection__card"
    >
      <strong class="web-server-connection__title">一次性导入浏览器本地资料库</strong>
      <template v-if="session.localImport.value.status === 'ready'">
        <p class="web-server-connection__desc">{{ importSummary }}</p>
        <p class="web-server-connection__hint">
          该操作会将浏览器 localStorage 中的旧资料原子导入当前服务端资料库，不会开启长期双向同步。
        </p>
        <div class="web-server-connection__actions">
          <button
            class="web-server-connection__btn web-server-connection__btn--primary"
            type="button"
            :disabled="session.busy.value"
            @click="handleImportLocal"
          >
            {{ session.importing.value ? '正在导入…' : '导入到当前服务端资料库' }}
          </button>
        </div>
      </template>
      <p v-else class="web-server-connection__desc" role="status">
        {{ session.localImport.value.reason }}
      </p>
    </div>
  </section>
</template>

<style scoped>
.web-server-connection {
  display: grid;
  gap: var(--am-space-4, 1rem);
}

.web-server-connection__card {
  display: grid;
  gap: var(--am-space-3, 0.75rem);
  padding: var(--am-space-4, 1rem);
  border: 1px solid var(--am-color-border, currentColor);
  border-radius: var(--am-radius-md, 0.75rem);
  background: var(--am-color-surface-subtle, transparent);
}

.web-server-connection__header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--am-space-2, 0.5rem);
}

.web-server-connection__title {
  font-size: var(--am-font-size-md, 0.95rem);
  color: var(--am-color-text, inherit);
}

.web-server-connection__badge {
  padding: 0.15rem 0.5rem;
  border-radius: 999px;
  font-size: var(--am-font-size-xs, 0.75rem);
  border: 1px solid var(--am-color-border, currentColor);
  color: var(--am-color-text-secondary, inherit);
}

.web-server-connection__badge[data-status='connected'] {
  color: var(--am-color-success, inherit);
  border-color: color-mix(
    in srgb,
    var(--am-color-success, currentColor) 45%,
    var(--am-color-border, currentColor)
  );
}

.web-server-connection__badge[data-status='error'] {
  color: var(--am-color-danger, inherit);
}

.web-server-connection__desc,
.web-server-connection__meta,
.web-server-connection__hint,
.web-server-connection__alert,
.web-server-connection__status {
  margin: 0;
  font-size: var(--am-font-size-sm, 0.875rem);
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.web-server-connection__desc,
.web-server-connection__meta,
.web-server-connection__hint {
  color: var(--am-color-text-secondary, inherit);
}

.web-server-connection__form,
.web-server-connection__field {
  display: grid;
  gap: var(--am-space-2, 0.5rem);
}

.web-server-connection__input {
  padding: 0.5rem 0.75rem;
  border: 1px solid var(--am-color-border, currentColor);
  border-radius: var(--am-radius-sm, 0.5rem);
  background: var(--am-color-surface, transparent);
  color: var(--am-color-text, inherit);
  font: inherit;
}

.web-server-connection__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--am-space-2, 0.5rem);
}

.web-server-connection__btn {
  padding: 0.45rem 0.85rem;
  border: 1px solid var(--am-color-border, currentColor);
  border-radius: var(--am-radius-sm, 0.5rem);
  background: var(--am-color-surface, transparent);
  color: var(--am-color-text, inherit);
  font: inherit;
  cursor: pointer;
}

.web-server-connection__btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.web-server-connection__btn--primary {
  border-color: var(--am-color-accent, currentColor);
  background: var(--am-color-accent, CanvasText);
  color: var(--am-color-on-accent, Canvas);
}

.web-server-connection__alert {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--am-space-2, 0.5rem);
  padding: var(--am-space-2, 0.5rem) var(--am-space-3, 0.75rem);
  border-radius: var(--am-radius-sm, 0.5rem);
  color: var(--am-color-danger, inherit);
  background: var(--am-color-danger-container, transparent);
}

.web-server-connection__status {
  color: var(--am-color-info, inherit);
}
</style>
