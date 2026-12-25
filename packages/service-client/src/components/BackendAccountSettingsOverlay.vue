<script setup lang="ts">
import {
  AppDialog,
  AppIcon,
  BottomSheet,
  ConfirmationDialog,
  createConfirmationDialogController,
  useBackNavigationScope,
} from '@any-music/ui'
import DialogPages from '@any-music/ui/components/DialogPages.vue'
import { computed, nextTick, onScopeDispose, shallowRef, useTemplateRef, watch } from 'vue'

import type { BackendSourceAccount } from '../api/accounts'
import {
  backendAccountNameError,
  backendAccountStatusText,
  backendPlatformSummary,
  canBackendAccountLogin,
  isBackendAccountSignedIn,
  type BackendAccountSettingsController,
} from '../platform/use-backend-account-settings'

/** Backend account workflows mirror Desktop AccountSettingsOverlay inside the protected overlay host. */
const props = defineProps<{
  settings: BackendAccountSettingsController
  isMobileLayout?: boolean
  overlayTarget?: HTMLElement | null
  suspended?: boolean
}>()

const confirmation = createConfirmationDialogController()
watch(
  [() => props.settings.detailOpen.value, () => props.suspended],
  ([open, suspended]) => {
    if (!open || suspended) confirmation.cancel()
  },
  { flush: 'sync' },
)
useBackNavigationScope({
  active: () => Boolean(confirmation.activeRequest.value),
  layer: 'modal',
  handle: confirmation.cancel,
})
onScopeDispose(confirmation.dispose)

const busy = computed(() => props.settings.busy.value || props.settings.checking.value)
const returning = shallowRef(false)
watch(
  () => props.settings.breadcrumbs.value.length,
  (depth, previous) => {
    returning.value = depth < previous
  },
  { flush: 'sync' },
)

const platformAccounts = computed(() =>
  props.settings.accounts.value.filter(
    (account) => account.platformId === props.settings.selectedPlatform.value,
  ),
)

const createNameError = computed(() =>
  props.settings.createName.value
    ? backendAccountNameError(
        props.settings.allAccounts.value,
        props.settings.addPlatform.value,
        props.settings.createName.value,
      )
    : '',
)

const renameError = computed(() =>
  props.settings.selectedAccount.value
    ? backendAccountNameError(
        props.settings.allAccounts.value,
        props.settings.selectedAccount.value.platformId,
        props.settings.nameDraft.value,
        props.settings.selectedAccount.value.id,
      )
    : '',
)

const loginSteps = [
  { id: 'choose', label: '选择方式' },
  { id: 'verify', label: '登录与验证' },
  { id: 'complete', label: '完成' },
] as const

const loginStep = computed(() => {
  const account = props.settings.selectedAccount.value
  if (!account) return 'choose'
  if (props.settings.loginPhase.value === 'complete' || !canBackendAccountLogin(account)) {
    return 'complete'
  }
  return props.settings.loginPhase.value === 'choose' ? 'choose' : 'verify'
})

const loginHeading = computed(() =>
  loginStep.value === 'choose'
    ? '选择登录方式'
    : loginStep.value === 'complete'
      ? '登录完成'
      : '登录与验证',
)
const loginStepHeading = useTemplateRef<HTMLHeadingElement>('loginStepHeading')
watch(loginStep, async () => {
  await nextTick()
  loginStepHeading.value?.focus({ preventScroll: true })
})

function listStatusMessage(account: BackendSourceAccount): string {
  const status = backendAccountStatusText(account)
  const result = props.settings.checkResults.value.get(account.id)
  if (!account.enabled || !result?.message) return status
  return result.status === 'signed-in' && status === '已登录'
    ? result.message
    : `${status} · ${result.message}`
}

function handleConfirmDelete(account: BackendSourceAccount): void {
  void props.settings.requestRemove(account, (request) =>
    !props.settings.detailOpen.value || props.suspended
      ? Promise.resolve(false)
      : confirmation.confirm(request),
  )
}
</script>

<template>
  <Teleport :to="overlayTarget ?? 'body'" :disabled="!overlayTarget">
    <component
      :is="isMobileLayout ? BottomSheet : AppDialog"
      class="account-settings-dialog"
      :open="settings.detailOpen.value"
      :title="settings.title.value"
      :suspended="suspended || Boolean(confirmation.activeRequest.value)"
      :back-action="settings.back"
      size="compact"
      @close="settings.closeDetail"
    >
      <div class="settings-form native-settings account-settings-dialog__content">
        <DialogPages
          :page="settings.section.value ?? 'root'"
          :returning="returning"
          focus-selector="button:not(:disabled), input:not(:disabled)"
        >
          <nav class="account-path" aria-label="账号管理路径" tabindex="0">
            <ol>
              <li v-for="(item, index) in settings.breadcrumbs.value" :key="item.id">
                <span v-if="index" class="account-path__separator" aria-hidden="true">/</span>
                <span v-if="index === settings.breadcrumbs.value.length - 1" aria-current="page">{{
                  item.label
                }}</span>
                <button v-else type="button" @click="settings.navigate(item.id)">
                  {{ item.label }}
                </button>
              </li>
            </ol>
          </nav>

          <p v-if="settings.error.value" class="settings-form__error" role="alert">
            {{ settings.error.value }}
          </p>

          <form
            v-if="settings.section.value === 'add'"
            class="settings-form settings-form__card"
            @submit.prevent="
              !createNameError &&
              settings.createName.value.trim() &&
              settings.add(settings.addPlatform.value, settings.createName.value.trim())
            "
          >
            <div class="settings-form__heading">
              <h4>账号信息</h4>
              <p class="settings-form__hint">
                选择平台并填写名称，扫码登录成功后才会添加到账号列表，Cookie 由后端加密保存。
              </p>
            </div>
            <div class="native-settings__grid">
              <div class="settings-form__field">
                <span>平台</span>
                <button
                  class="native-settings__button account-create__platform"
                  type="button"
                  :disabled="busy"
                  aria-haspopup="dialog"
                  aria-label="选择平台"
                  @click="settings.showSection('platform')"
                >
                  <span>{{ settings.platformLabel(settings.addPlatform.value) }}</span>
                  <AppIcon name="arrow-right" :size="16" />
                </button>
              </div>
              <label class="settings-form__field">
                <span>账号名称</span>
                <input
                  v-model="settings.createName.value"
                  :disabled="busy"
                  required
                  maxlength="64"
                  placeholder="给账号起一个名字"
                />
              </label>
            </div>
            <p v-if="createNameError" class="settings-form__error" role="alert">
              {{ createNameError }}
            </p>
            <div class="settings-form__footer">
              <button
                class="settings-form__save"
                type="submit"
                :disabled="busy || !!createNameError || !settings.createName.value.trim()"
              >
                添加并登录
              </button>
            </div>
          </form>

          <div
            v-else-if="settings.section.value === 'platform'"
            class="native-settings__entries"
            aria-label="可选平台"
          >
            <button
              v-for="platform in settings.platforms"
              :key="platform.id"
              class="native-settings__entry"
              type="button"
              :disabled="busy"
              :aria-pressed="settings.addPlatform.value === platform.id"
              @click="settings.choosePlatform(platform.id)"
            >
              <AppIcon name="music" />
              <span>
                <strong>{{ platform.name }}</strong>
                <small>{{ backendPlatformSummary(settings.accounts.value, platform.id) }}</small>
              </span>
              <AppIcon
                :name="settings.addPlatform.value === platform.id ? 'check' : 'arrow-right'"
                :size="18"
              />
            </button>
          </div>

          <template v-else-if="settings.section.value === 'accounts'">
            <p v-if="!platformAccounts.length" class="native-settings__empty">
              此平台尚未添加账号。
            </p>
            <ul v-else class="account-list" aria-label="已保存的账号">
              <li v-for="account in platformAccounts" :key="account.id" class="account-list__item">
                <button
                  class="native-settings__entry account-list__details"
                  type="button"
                  :disabled="busy"
                  :aria-label="`管理 ${account.name}`"
                  @click="settings.selectAccountDetail(account)"
                >
                  <AppIcon name="user" />
                  <span>
                    <strong>{{ account.name }}</strong>
                    <small role="status" aria-atomic="true">
                      {{ listStatusMessage(account) }}
                      <template v-if="account.platformNickname">
                        · {{ account.platformNickname }}</template
                      >
                    </small>
                  </span>
                  <AppIcon name="arrow-right" :size="18" />
                </button>
                <button
                  class="native-settings__button account-list__check"
                  type="button"
                  :disabled="busy || !account.enabled"
                  :aria-label="`检测 ${account.name}`"
                  @click="settings.checkAccount(account)"
                >
                  <AppIcon name="refresh" :size="16" />{{
                    settings.checkingId.value === account.id ? '检测中…' : '检测'
                  }}
                </button>
              </li>
            </ul>
          </template>

          <template v-else-if="settings.selectedAccount.value">
            <template v-if="settings.section.value === 'details'">
              <div class="native-settings__identity">
                <AppIcon name="user" :size="28" />
                <div>
                  <strong>{{ settings.selectedAccount.value.name }}</strong>
                  <p class="settings-form__hint">
                    {{ settings.platformLabel(settings.selectedAccount.value.platformId) }} ·
                    {{ backendAccountStatusText(settings.selectedAccount.value) }}
                  </p>
                </div>
              </div>
              <div class="native-settings__entries">
                <button
                  class="native-settings__entry"
                  type="button"
                  :disabled="busy"
                  @click="settings.showSection('name')"
                >
                  <AppIcon name="edit" />
                  <span>
                    <strong>账号名称</strong>
                    <small>{{ settings.selectedAccount.value.name }}</small>
                  </span>
                  <AppIcon name="arrow-right" :size="18" />
                </button>
                <button
                  class="native-settings__entry"
                  type="button"
                  :disabled="busy || !canBackendAccountLogin(settings.selectedAccount.value)"
                  @click="settings.selectLogin(settings.selectedAccount.value)"
                >
                  <AppIcon name="qr-code" />
                  <span>
                    <strong>登录 / 验证</strong>
                    <small>{{
                      !settings.selectedAccount.value.enabled
                        ? '启用账号后可登录'
                        : canBackendAccountLogin(settings.selectedAccount.value)
                          ? '使用官方客户端扫码登录'
                          : isBackendAccountSignedIn(settings.selectedAccount.value)
                            ? '已登录，可检测当前状态'
                            : '登录待确认，请先检测账号'
                    }}</small>
                  </span>
                  <AppIcon name="arrow-right" :size="18" />
                </button>
                <button
                  class="native-settings__entry"
                  type="button"
                  :disabled="busy || !settings.selectedAccount.value.enabled"
                  @click="settings.checkAccount(settings.selectedAccount.value)"
                >
                  <AppIcon name="refresh" />
                  <span>
                    <strong>{{
                      settings.checkingId.value === settings.selectedAccount.value.id
                        ? '正在检测…'
                        : '检测账号状态'
                    }}</strong>
                    <small>{{
                      settings.checkResults.value.get(settings.selectedAccount.value.id)?.message ||
                      '检查当前登录是否有效'
                    }}</small>
                  </span>
                  <AppIcon name="arrow-right" :size="18" />
                </button>
              </div>
              <div class="native-settings__heading native-settings__heading--row">
                <div>
                  <h4>启用账号</h4>
                  <p class="settings-form__hint">停用会立即吊销此账号的播放句柄并停止请求。</p>
                </div>
                <button
                  class="settings-switch"
                  type="button"
                  role="switch"
                  :aria-checked="settings.selectedAccount.value.enabled"
                  aria-label="启用账号"
                  :disabled="busy"
                  @click="settings.toggleEnabled(settings.selectedAccount.value)"
                >
                  <span class="settings-switch__thumb"></span>
                </button>
              </div>
            </template>

            <form
              v-else-if="settings.section.value === 'name'"
              class="settings-form settings-form__card"
              @submit.prevent="
                !renameError &&
                settings.saveName(settings.selectedAccount.value, settings.nameDraft.value)
              "
            >
              <label class="settings-form__field">
                <span class="settings-form__heading">
                  <strong>自定义名称</strong>
                  <small class="settings-form__hint">
                    同一平台的账号名称不能重复，其他平台可使用相同名称。
                  </small>
                </span>
                <input
                  v-model="settings.nameDraft.value"
                  required
                  maxlength="64"
                  :disabled="busy"
                  :aria-invalid="!!renameError"
                />
              </label>
              <p v-if="renameError" class="settings-form__error" role="alert">
                {{ renameError }}
              </p>
              <div class="settings-form__footer">
                <button class="settings-form__save" type="submit" :disabled="busy || !!renameError">
                  保存名称
                </button>
              </div>
            </form>

            <section
              v-else-if="settings.section.value === 'login'"
              class="login-panel"
              aria-label="账号登录"
              :aria-busy="busy"
            >
              <ol class="login-panel__steps" aria-label="登录步骤">
                <li v-for="(item, index) in loginSteps" :key="item.id">
                  <button
                    type="button"
                    class="login-panel__step"
                    :aria-current="loginStep === item.id ? 'step' : undefined"
                    :disabled="item.id !== 'choose' || loginStep !== 'verify'"
                    @click="settings.chooseMethod"
                  >
                    <span class="login-panel__step-number">{{ index + 1 }}</span
                    >{{ item.label }}
                  </button>
                </li>
              </ol>
              <div class="settings-form__heading">
                <h4 ref="loginStepHeading" class="login-panel__heading" tabindex="-1">
                  {{ loginHeading }}
                </h4>
              </div>
              <div class="login-panel__viewport">
                <DialogPages
                  :page="loginStep === 'verify' ? 'qr' : loginStep"
                  :returning="loginStep === 'choose'"
                  focus-selector="input:not(:disabled), button:not(:disabled)"
                >
                  <div class="login-panel__page">
                    <div
                      v-if="loginStep === 'choose'"
                      class="native-settings__entries"
                      aria-label="登录方式"
                    >
                      <button
                        class="native-settings__entry"
                        type="button"
                        :disabled="busy"
                        @click="settings.beginQr"
                      >
                        <AppIcon name="qr-code" />
                        <span>
                          <strong>二维码登录</strong>
                          <small>使用平台手机客户端扫码</small>
                        </span>
                        <AppIcon name="arrow-right" :size="18" />
                      </button>
                    </div>

                    <div
                      class="login-panel__status"
                      :class="{ 'login-panel__status--success': loginStep === 'complete' }"
                      role="status"
                      aria-live="polite"
                    >
                      <AppIcon :name="loginStep === 'complete' ? 'check' : 'info'" />
                      <p>
                        {{
                          !settings.selectedAccount.value.enabled
                            ? '账号已停用，启用后可登录或检测。'
                            : !canBackendAccountLogin(settings.selectedAccount.value)
                              ? '账号已登录。检测确认失效后，可以重新登录。'
                              : settings.loginStatus.value || '请选择登录方式。'
                        }}
                      </p>
                    </div>

                    <div v-if="loginStep === 'complete'" class="settings-form__footer">
                      <p
                        v-if="
                          settings.checkResults.value.get(settings.selectedAccount.value.id)
                            ?.message
                        "
                        class="settings-form__hint"
                        role="status"
                      >
                        {{
                          settings.checkResults.value.get(settings.selectedAccount.value.id)
                            ?.message
                        }}
                      </p>
                      <button
                        class="native-settings__button"
                        type="button"
                        :disabled="busy || !settings.selectedAccount.value.enabled"
                        @click="settings.checkAccount(settings.selectedAccount.value)"
                      >
                        <AppIcon name="refresh" :size="16" />{{
                          settings.checkingId.value === settings.selectedAccount.value.id
                            ? '检测中…'
                            : '检测账号状态'
                        }}
                      </button>
                    </div>

                    <div v-else-if="loginStep === 'verify'" class="qr-login">
                      <div
                        v-if="settings.loginPhase.value === 'generating'"
                        class="qr-login__loading"
                        role="status"
                      >
                        <AppIcon class="qr-login__spinner" name="refresh" :size="32" />
                        <p class="settings-form__hint">正在加载二维码…</p>
                      </div>
                      <template v-else-if="settings.qrImage.value">
                        <div class="qr-login__code">
                          <img
                            :src="settings.qrImage.value"
                            width="240"
                            height="240"
                            :alt="`${settings.platformLabel(settings.selectedAccount.value.platformId)}登录二维码`"
                            referrerpolicy="no-referrer"
                          />
                          <p>请用另一台设备扫码并在平台客户端确认。</p>
                        </div>
                        <p class="settings-form__hint">
                          使用{{
                            settings.platformLabel(settings.selectedAccount.value.platformId)
                          }}手机客户端扫码，并在手机上确认。
                        </p>
                      </template>
                      <button
                        v-if="settings.loginPhase.value !== 'generating'"
                        class="native-settings__button qr-login__regenerate"
                        type="button"
                        :disabled="busy"
                        @click="settings.beginQr"
                      >
                        <AppIcon name="refresh" :size="16" />{{
                          settings.loginPhase.value === 'expired'
                            ? '二维码已过期，重新生成'
                            : '重新生成二维码'
                        }}
                      </button>
                    </div>
                  </div>
                </DialogPages>
              </div>
            </section>
          </template>
        </DialogPages>
      </div>

      <template #footer>
        <div class="native-settings account-settings-dialog__actions">
          <div class="settings-form__footer">
            <button class="native-settings__button" type="button" @click="settings.back">
              {{ settings.isDialogRoot.value ? '关闭' : '返回' }}
            </button>
            <button
              v-if="settings.section.value === 'details' && settings.selectedAccount.value"
              class="native-settings__button native-settings__button--danger"
              type="button"
              :disabled="busy"
              aria-haspopup="dialog"
              @click="handleConfirmDelete(settings.selectedAccount.value)"
            >
              删除账号
            </button>
            <button
              v-if="settings.checking.value"
              class="native-settings__button"
              type="button"
              @click="settings.cancelChecks"
            >
              取消检测
            </button>
            <button
              v-if="settings.section.value === 'accounts'"
              class="settings-form__save"
              type="button"
              :disabled="busy"
              @click="settings.startAdd(settings.selectedPlatform.value)"
            >
              <AppIcon name="plus" :size="16" />添加账号
            </button>
          </div>
        </div>
      </template>
    </component>
    <ConfirmationDialog
      :request="confirmation.activeRequest.value"
      @confirm="confirmation.accept"
      @cancel="confirmation.cancel"
    />
  </Teleport>
</template>

<style scoped>
.account-settings-dialog__content {
  gap: var(--am-space-3);
}
.account-settings-dialog__content :deep(.settings-form) {
  gap: var(--am-space-4);
}
.account-settings-dialog__content :deep(.native-settings__entry) {
  min-block-size: 64px;
  padding: var(--am-space-3);
}
.account-settings-dialog__actions :deep(button) {
  inline-size: fit-content;
  max-inline-size: 100%;
  flex: 0 0 auto;
}
.account-settings-dialog__actions :deep(.settings-form__footer) {
  justify-content: flex-end;
  gap: var(--am-space-2);
}
.account-settings-dialog :deep(.bottom-sheet__panel--compact) {
  min-block-size: 0;
  max-block-size: 85dvh;
}
.account-settings-dialog :deep(.bottom-sheet__footer) {
  padding-block-end: max(var(--am-space-4), env(safe-area-inset-bottom));
}
.account-create__platform {
  inline-size: 100%;
  justify-content: space-between;
  text-align: start;
}
.account-path {
  min-inline-size: 0;
  max-inline-size: 100%;
  overflow-x: auto;
  scrollbar-width: none;
  padding-block: var(--am-space-2);
  color: var(--am-color-text-secondary);
  font-size: var(--am-font-size-xs);
}
.account-path::-webkit-scrollbar {
  display: none;
}
.account-path ol,
.account-path li {
  display: flex;
  align-items: center;
  gap: var(--am-space-2);
  margin: 0;
  padding: 0;
  list-style: none;
  white-space: nowrap;
}
.account-path li {
  flex: 0 0 auto;
}
.account-path button {
  border: 0;
  padding: var(--am-space-2) var(--am-space-1);
  border-radius: var(--am-radius-detail);
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.account-path [aria-current] {
  color: var(--am-color-text);
  font-weight: 650;
}
.account-path button:hover {
  color: var(--am-color-primary);
  background: var(--am-color-surface-hover);
}
.account-path:focus-visible,
.account-path button:focus-visible {
  outline: var(--am-focus-ring);
  outline-offset: -2px;
}
.account-path__separator {
  opacity: 0.5;
}
.account-list {
  border: 1px solid var(--am-color-border);
  border-radius: var(--am-radius-card);
  overflow: hidden;
}
.account-list__item {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  column-gap: var(--am-space-2);
  background: var(--am-color-surface);
}
.account-list__item + .account-list__item {
  border-block-start: 1px solid var(--am-color-border);
}
.account-list__details {
  min-block-size: 64px;
  padding: var(--am-space-3);
}
.account-list__check {
  margin-inline-end: var(--am-space-3);
  padding-inline: var(--am-space-3);
}
@container native-settings (max-width: 340px) {
  .account-list__details {
    grid-template-columns: minmax(0, 1fr) auto;
    gap: var(--am-space-2);
  }
  .account-list__details > :first-child {
    display: none;
  }
}
.login-panel,
.login-panel__page {
  display: grid;
  gap: var(--am-space-4);
  min-inline-size: 0;
}
.login-panel__heading {
  margin: 0;
  font-size: var(--am-font-size-sm);
  color: var(--am-color-text);
}
.login-panel__viewport {
  overflow: hidden;
  padding: 2px;
  margin: -2px;
}
.login-panel__steps {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--am-space-2);
  margin: 0;
  padding: 0;
  list-style: none;
}
.login-panel__step {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--am-space-2);
  inline-size: 100%;
  min-block-size: 44px;
  border: 1px solid transparent;
  border-radius: var(--am-radius-control);
  background: var(--am-color-surface-subtle);
  color: var(--am-color-text-secondary);
  font: inherit;
  font-size: var(--am-font-size-xs);
  line-height: 1.5;
  padding: var(--am-space-2);
  cursor: pointer;
}
.login-panel__step:disabled {
  cursor: default;
  opacity: 1;
}
.login-panel__step:not(:disabled) {
  border-color: var(--am-color-border);
}
.login-panel__step:not(:disabled):hover,
.login-panel__step[aria-current] {
  background: var(--am-color-primary-soft);
  color: var(--am-color-primary);
}
.login-panel__step[aria-current] {
  font-weight: 650;
}
.login-panel__step:focus-visible {
  outline: 2px solid var(--am-color-primary);
  outline-offset: 2px;
}
.login-panel__status {
  display: flex;
  align-items: flex-start;
  gap: var(--am-space-3);
  padding: var(--am-space-4);
  border-radius: var(--am-radius-control);
  background: var(--am-color-surface-subtle);
  line-height: 1.7;
}
.login-panel__status p {
  margin: 0;
  overflow-wrap: anywhere;
}
.login-panel__status--success {
  color: var(--am-color-primary);
  background: var(--am-color-primary-soft);
}
.qr-login {
  display: grid;
  min-inline-size: 0;
  justify-items: center;
  gap: var(--am-space-3);
  padding: var(--am-space-4);
  border: 1px solid var(--am-color-border);
  border-radius: var(--am-radius-card);
  text-align: center;
}
.qr-login__loading {
  display: flex;
  min-block-size: 240px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--am-space-3);
}
.qr-login__spinner {
  color: var(--am-color-primary);
  animation: qr-login-spin 1s linear infinite;
}
.qr-login__code img {
  display: block;
  margin-inline: auto;
  max-inline-size: 100%;
  block-size: auto;
  background: #fff;
  border-radius: var(--am-radius-control);
}
.qr-login__code p {
  margin: var(--am-space-3) 0 0;
  font-size: var(--am-font-size-xs);
  line-height: 1.7;
  color: var(--am-color-text-secondary);
}
.qr-login .qr-login__regenerate {
  justify-self: center;
}
@keyframes qr-login-spin {
  to {
    transform: rotate(360deg);
  }
}
@container native-settings (max-width: 360px) {
  .login-panel__steps {
    gap: var(--am-space-1);
  }
  .login-panel__step {
    gap: var(--am-space-1);
    padding-inline: var(--am-space-1);
  }
}
@media (prefers-reduced-motion: reduce) {
  .qr-login__spinner {
    animation: none;
  }
}
</style>
