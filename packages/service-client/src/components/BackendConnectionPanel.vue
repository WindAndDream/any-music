<script setup lang="ts">
import { computed, shallowRef, useId, watch } from 'vue'

import type { BackendSessionStore } from '../platform/backend-session-store'

const props = defineProps<{
  session: BackendSessionStore
  title?: string
  hint?: string
}>()

const urlDraft = shallowRef(props.session.serverUrl.value)
const tokenDraft = shallowRef('')
const rememberTokenDraft = shallowRef(props.session.rememberToken.value)
const urlInputId = useId()
const tokenInputId = useId()
const rememberTokenInputId = useId()

watch(
  () => props.session.serverUrl.value,
  (next) => {
    urlDraft.value = next
  },
)

watch(
  () => props.session.rememberToken.value,
  (next) => {
    rememberTokenDraft.value = next
  },
)

const statusLabel = computed(() => {
  if (props.session.status.value === 'connecting') return '连接中…'
  if (props.session.status.value === 'connected') {
    return props.session.runtimeMode.value === 'local-service' ? '已连接本机后端' : '已连接云端后端'
  }
  if (props.session.status.value === 'error') return '连接异常'
  return '未连接'
})

const tokenPlaceholder = computed(() =>
  props.session.hasSavedToken.value
    ? '已记住访问令牌；留空将继续沿用，输入新值可覆盖'
    : '本机模式留空；公网部署填入 RS256 Bearer Token',
)

const errorMessage = computed(
  () => props.session.startupAlert.value?.message || props.session.syncErrorMessage.value,
)

async function handleConnect(): Promise<void> {
  const ok = await props.session.connect({
    serverUrl: urlDraft.value,
    token: tokenDraft.value.trim() || undefined,
    ...(props.session.allowRememberTokenToggle ? { rememberToken: rememberTokenDraft.value } : {}),
  })
  if (ok) tokenDraft.value = ''
}
</script>

<template>
  <section class="backend-connection">
    <div class="backend-connection__card">
      <div class="backend-connection__header">
        <div>
          <h4>{{ props.title ?? '统一后端服务' }}</h4>
          <p class="backend-connection__subtitle">
            {{
              props.hint ??
              '资料库、歌单、标签、封面与音乐平台账号统一由 Rust 后端托管，支持本机回环或公网 HTTPS 部署。'
            }}
          </p>
        </div>
        <span class="backend-connection__badge" :data-status="props.session.status.value">
          {{ statusLabel }}
        </span>
      </div>

      <dl v-if="props.session.isConnected.value" class="backend-connection__meta">
        <div>
          <dt>服务地址</dt>
          <dd>{{ props.session.serverUrl.value }}</dd>
        </div>
        <div>
          <dt>资料库版本</dt>
          <dd>v{{ props.session.libraryRevision.value ?? '—' }}</dd>
        </div>
        <div>
          <dt>同步状态</dt>
          <dd>
            {{
              props.session.pendingWrites.value > 0
                ? `正在保存 (${props.session.pendingWrites.value})`
                : '已同步'
            }}
          </dd>
        </div>
      </dl>

      <form class="backend-connection__form" @submit.prevent="handleConnect">
        <label :for="urlInputId" class="backend-connection__label">
          <span>后端服务地址</span>
          <input
            :id="urlInputId"
            v-model="urlDraft"
            type="url"
            autocomplete="off"
            spellcheck="false"
            placeholder="http://127.0.0.1:8787"
            :disabled="!props.session.allowServerUrlEdit || props.session.busy.value"
          />
        </label>

        <label :for="tokenInputId" class="backend-connection__label">
          <span>访问令牌（仅公网 Bearer 模式需要）</span>
          <input
            :id="tokenInputId"
            v-model="tokenDraft"
            type="password"
            autocomplete="off"
            spellcheck="false"
            :placeholder="tokenPlaceholder"
            :disabled="props.session.busy.value"
          />
        </label>

        <label
          v-if="props.session.allowRememberTokenToggle"
          :for="rememberTokenInputId"
          class="backend-connection__checkbox"
        >
          <input
            :id="rememberTokenInputId"
            v-model="rememberTokenDraft"
            type="checkbox"
            class="backend-connection__checkbox-input"
            :disabled="props.session.busy.value"
          />
          <span>记住访问令牌（保存在当前浏览器本地存储，仅建议在可信设备开启）</span>
        </label>

        <div class="backend-connection__actions">
          <button
            type="submit"
            class="backend-connection__btn backend-connection__btn--primary"
            :disabled="props.session.busy.value || !urlDraft.trim()"
          >
            {{ props.session.isConnected.value ? '重新连接 / 切换地址' : '连接后端' }}
          </button>
          <button
            v-if="props.session.isConnected.value"
            type="button"
            class="backend-connection__btn"
            :disabled="props.session.busy.value"
            @click="props.session.reloadFromServer()"
          >
            从后端刷新
          </button>
          <button
            v-if="props.session.isConnected.value"
            type="button"
            class="backend-connection__btn backend-connection__btn--danger"
            :disabled="props.session.busy.value"
            @click="props.session.disconnect()"
          >
            断开连接
          </button>
        </div>
      </form>

      <p
        v-if="errorMessage"
        class="backend-connection__notice backend-connection__notice--error"
        role="alert"
      >
        {{ errorMessage }}
      </p>
      <p
        v-else-if="props.session.noticeMessage.value"
        class="backend-connection__notice"
        role="status"
      >
        {{ props.session.noticeMessage.value }}
      </p>
    </div>

    <div
      v-if="props.session.isConnected.value && props.session.localImport.value.status !== 'absent'"
      class="backend-connection__card"
    >
      <h4>一次性本地资料导入</h4>
      <template v-if="props.session.localImport.value.status === 'ready'">
        <p class="backend-connection__subtitle">
          检测到旧版浏览器本地资料（{{ props.session.localImport.value.counts.tracks }} 首曲目、{{
            props.session.localImport.value.counts.playlists
          }}
          个歌单、{{ props.session.localImport.value.counts.history }} 条播放历史）。
        </p>
        <div class="backend-connection__actions">
          <button
            type="button"
            class="backend-connection__btn backend-connection__btn--primary"
            :disabled="props.session.busy.value"
            @click="props.session.importLocalLibrary()"
          >
            {{ props.session.importing.value ? '正在导入…' : '导入到当前后端资料库' }}
          </button>
        </div>
      </template>
      <p v-else class="backend-connection__notice backend-connection__notice--error" role="status">
        {{ props.session.localImport.value.reason }}
      </p>
    </div>
  </section>
</template>

<style scoped>
.backend-connection {
  display: grid;
  gap: var(--am-space-4);
}
.backend-connection__card {
  display: grid;
  gap: var(--am-space-3);
  padding: var(--am-space-4);
  border: 1px solid var(--am-color-border);
  border-radius: var(--am-radius-card);
  background: var(--am-color-surface);
}
.backend-connection__header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--am-space-3);
}
.backend-connection h4,
.backend-connection p,
.backend-connection dl,
.backend-connection dd {
  margin: 0;
}
.backend-connection__subtitle {
  margin-block-start: var(--am-space-1);
  color: var(--am-color-text-secondary);
  font-size: var(--am-font-size-xs);
  line-height: 1.5;
}
.backend-connection__badge {
  flex: 0 0 auto;
  padding: 2px var(--am-space-2);
  border-radius: var(--am-radius-detail);
  background: var(--am-color-surface-subtle);
  color: var(--am-color-text-secondary);
  font-size: var(--am-font-size-xs);
  font-weight: 600;
}
.backend-connection__badge[data-status='connected'] {
  color: var(--am-color-success);
}
.backend-connection__badge[data-status='error'] {
  color: var(--am-color-danger);
}
.backend-connection__meta {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
  gap: var(--am-space-2);
  padding: var(--am-space-3);
  border-radius: var(--am-radius-sm);
  background: var(--am-color-surface-subtle);
  font-size: var(--am-font-size-xs);
}
.backend-connection__meta dt {
  color: var(--am-color-text-secondary);
}
.backend-connection__meta dd {
  font-weight: 600;
  overflow-wrap: anywhere;
}
.backend-connection__form {
  display: grid;
  gap: var(--am-space-3);
}
.backend-connection__label {
  display: grid;
  gap: var(--am-space-1);
  font-size: var(--am-font-size-sm);
  font-weight: 600;
}
.backend-connection__label input {
  min-block-size: 40px;
  padding: var(--am-space-2) var(--am-space-3);
  border: 1px solid var(--am-color-border-strong);
  border-radius: var(--am-radius-control);
  background: var(--am-color-background);
  color: var(--am-color-text);
  font: inherit;
}
.backend-connection__checkbox {
  display: flex;
  align-items: flex-start;
  gap: var(--am-space-2);
  color: var(--am-color-text-secondary);
  font-size: var(--am-font-size-xs);
  line-height: 1.5;
  cursor: pointer;
}
.backend-connection__checkbox-input {
  flex: 0 0 auto;
  margin-block-start: 2px;
  accent-color: var(--am-color-primary);
}
.backend-connection__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--am-space-2);
}
.backend-connection__btn {
  min-block-size: 40px;
  padding: 0 var(--am-space-3);
  border: 1px solid var(--am-color-border-strong);
  border-radius: var(--am-radius-control);
  background: var(--am-color-surface);
  color: var(--am-color-text);
  font: inherit;
  font-size: var(--am-font-size-sm);
  font-weight: 600;
  cursor: pointer;
}
.backend-connection__btn--primary {
  border-color: var(--am-color-primary);
  background: var(--am-color-primary);
  color: var(--am-color-on-primary);
}
.backend-connection__btn--danger {
  border-color: var(--am-color-danger);
  color: var(--am-color-danger);
}
.backend-connection__btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}
.backend-connection__notice {
  padding: var(--am-space-2) var(--am-space-3);
  border-radius: var(--am-radius-sm);
  background: var(--am-color-surface-subtle);
  font-size: var(--am-font-size-xs);
}
.backend-connection__notice--error {
  color: var(--am-color-danger);
}
</style>
