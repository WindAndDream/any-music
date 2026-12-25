import { formatAppErrorMessage, toAppErrorState } from '@any-music/core'
import { createEditingSession, useToastNotice, type ConfirmAction } from '@any-music/ui'
import QRCode from 'qrcode'
import { computed, onScopeDispose, shallowRef, toValue, type MaybeRefOrGetter } from 'vue'

import type { BackendAccountPlatformId, BackendSourceAccount } from '../api/accounts'
import { BACKEND_SOURCE_PLATFORMS } from '../features/backend-music-sources'
import type { BackendAccountRuntime } from './backend-account-runtime'

export type BackendAccountSection = 'add' | 'platform' | 'accounts' | 'details' | 'name' | 'login'

export interface BackendAccountPathItem {
  id: BackendAccountSection | 'root'
  label: string
}

export interface BackendAccountCheckResult {
  status: 'signed-in' | 'signed-out' | 'unavailable'
  message: string
  checkedAtMs: number
}

export type BackendLoginPhase =
  | 'choose'
  | 'generating'
  | 'waiting'
  | 'scanned'
  | 'expired'
  | 'complete'

const SECTION_TITLES: Record<BackendAccountSection, string> = {
  add: '添加账号',
  platform: '选择平台',
  accounts: '平台账号',
  details: '账号详情',
  name: '账号名称',
  login: '登录与验证',
}

export function isBackendAccountSignedIn(account: BackendSourceAccount): boolean {
  return account.state.login === 'signed-in'
}

export function canBackendAccountLogin(account: BackendSourceAccount): boolean {
  return (
    account.enabled &&
    (account.authentication === 'anonymous' ||
      account.state.login === 'signed-out' ||
      account.state.verification === 'required')
  )
}

export function backendAccountStatusText(account: BackendSourceAccount): string {
  if (!account.enabled) return '已停用'
  const login =
    account.state.login === 'signed-in'
      ? '已登录'
      : account.state.login === 'signed-out'
        ? '未登录'
        : '登录待确认'
  return [
    login,
    account.state.verification === 'required' ? '需要验证' : '',
    account.state.connection === 'unavailable' ? '连接不可用' : '',
  ]
    .filter(Boolean)
    .join(' · ')
}

export function backendPlatformSummary(
  accounts: readonly BackendSourceAccount[],
  platformId: BackendAccountPlatformId,
): string {
  const list = accounts.filter((account) => account.platformId === platformId && !account.pending)
  const active = list.filter((account) => account.enabled)
  const signedIn = active.filter(isBackendAccountSignedIn).length
  const disabled = list.filter((account) => !account.enabled).length
  const signedOut = active.filter((account) => account.state.login === 'signed-out').length
  const verification = active.filter((account) => account.state.verification === 'required').length
  const unknown = active.filter((account) => account.state.login === 'unknown').length
  const disconnected = active.filter((account) => account.state.connection === 'unavailable').length
  return `${list.length} 个账号 · ${signedIn} 个已登录${signedOut ? ` · ${signedOut} 个未登录` : ''}${verification ? ` · ${verification} 个需要验证` : ''}${unknown ? ` · ${unknown} 个登录待确认` : ''}${disconnected ? ` · ${disconnected} 个连接不可用` : ''}${disabled ? ` · ${disabled} 个已停用` : ''}`
}

export function backendAccountNameError(
  accounts: readonly BackendSourceAccount[],
  platformId: BackendAccountPlatformId,
  name: string,
  ignoreId?: string,
): string {
  const normalized = name.trim()
  if (!normalized || [...normalized].length > 64) return '账号名称需要 1–64 个字符。'
  return accounts.some(
    (account) =>
      !account.pending &&
      account.id !== ignoreId &&
      account.platformId === platformId &&
      account.name.trim() === normalized,
  )
    ? '此平台已有同名账号，请换一个名称。'
    : ''
}

export function useBackendAccountSettings(
  runtime: BackendAccountRuntime,
  platformOptions?: MaybeRefOrGetter<readonly { id: BackendAccountPlatformId; name: string }[]>,
) {
  const platforms = computed(() =>
    platformOptions ? toValue(platformOptions) : BACKEND_SOURCE_PLATFORMS,
  )
  const open = shallowRef(false)
  const busy = shallowRef(false)
  const error = shallowRef('')
  const removeNotice = useToastNotice({ durationMs: 5000 })
  const section = shallowRef<BackendAccountSection | null>(null)
  const dialogRoot = shallowRef<'add' | 'accounts'>('accounts')
  const addPlatform = shallowRef<BackendAccountPlatformId>(platforms.value[0]?.id ?? 'bilibili')
  const selectedPlatform = shallowRef<BackendAccountPlatformId>(
    platforms.value[0]?.id ?? 'bilibili',
  )
  const createName = shallowRef('')
  const nameDraft = shallowRef('')
  const editing = createEditingSession()
  const selectedId = shallowRef<string>()
  const loginAccount = shallowRef<BackendSourceAccount>()
  const loginPhase = shallowRef<BackendLoginPhase>('choose')
  const loginStatus = shallowRef('')
  const qrImage = shallowRef('')
  const checking = shallowRef(false)
  const checkingId = shallowRef<string>()
  const checkSummary = shallowRef('')
  const checkResults = shallowRef<ReadonlyMap<string, BackendAccountCheckResult>>(new Map())

  let navigationRevision = 0
  let checkRunId = 0
  let activeLoginId: string | undefined
  let pollTimer: ReturnType<typeof setTimeout> | undefined
  let cleanupPromise: Promise<void> = Promise.resolve()
  let disposed = false

  const supportsPlatform = (id: string): id is BackendAccountPlatformId =>
    platforms.value.some((platform) => platform.id === id)
  const platformLabel = (id: string): string =>
    platforms.value.find((platform) => platform.id === id)?.name ??
    (id === 'bilibili' ? '哔哩哔哩' : id === 'netease' ? '网易云音乐' : id)

  const savedAccounts = computed(() => runtime.accounts.value.filter((account) => !account.pending))

  const selectedAccount = computed(
    () =>
      runtime.accounts.value.find((account) => account.id === selectedId.value) ??
      loginAccount.value,
  )

  function clearPoll(): void {
    if (pollTimer !== undefined) {
      clearTimeout(pollTimer)
      pollTimer = undefined
    }
  }

  function endLogin(discardPending = true): void {
    clearPoll()
    const currentAccount = loginAccount.value
    const currentLoginId = activeLoginId
    activeLoginId = undefined
    loginAccount.value = undefined
    loginPhase.value = 'choose'
    loginStatus.value = ''
    qrImage.value = ''
    if (!currentAccount) return
    const prev = cleanupPromise
    cleanupPromise = prev
      .catch(() => {})
      .then(async () => {
        if (currentLoginId) {
          await runtime.cancelQrLogin(currentAccount.id, currentLoginId).catch(() => {})
        }
        if (discardPending && currentAccount.pending) {
          await runtime.deleteAccount(currentAccount.id).catch(() => {})
        }
      })
  }

  function showSection(value: BackendAccountSection): void {
    navigationRevision++
    editing.reset()
    if (section.value === 'login' && value === 'details') {
      const account = selectedAccount.value
      if (account?.pending) {
        addPlatform.value = account.platformId
        createName.value = account.name
        value = 'add'
      } else if (!savedAccounts.value.some((item) => item.id === selectedId.value)) {
        value = 'accounts'
      }
    }
    if (section.value === 'login' && value !== 'login') endLogin()
    error.value = ''
    if (value === 'add' || value === 'accounts') selectedId.value = undefined
    if (value === 'name' && selectedAccount.value) {
      nameDraft.value = selectedAccount.value.name
    }
    section.value = value
  }

  function startAdd(
    platform?: BackendAccountPlatformId,
    options: { standalone?: boolean } = {},
  ): void {
    if (platform && !supportsPlatform(platform)) return
    dialogRoot.value = platform && !options.standalone ? 'accounts' : 'add'
    if (platform) {
      selectedPlatform.value = platform
      addPlatform.value = platform
    }
    showSection('add')
  }

  function selectPlatform(platform: BackendAccountPlatformId): void {
    if (!supportsPlatform(platform)) return
    selectedPlatform.value = platform
    dialogRoot.value = 'accounts'
    showSection('accounts')
  }

  function choosePlatform(platform: BackendAccountPlatformId): void {
    if (!supportsPlatform(platform)) return
    addPlatform.value = platform
    if (dialogRoot.value === 'accounts') selectedPlatform.value = platform
    showSection('add')
  }

  function selectAccountDetail(account: BackendSourceAccount): void {
    if (!supportsPlatform(account.platformId)) return
    if (section.value === 'login') endLogin()
    selectedId.value = account.id
    selectedPlatform.value = account.platformId
    dialogRoot.value = 'accounts'
    showSection('details')
  }

  function selectLogin(account: BackendSourceAccount): void {
    if (!supportsPlatform(account.platformId)) return
    clearPoll()
    activeLoginId = undefined
    qrImage.value = ''
    selectedId.value = account.id
    selectedPlatform.value = account.platformId
    dialogRoot.value = 'accounts'
    loginAccount.value = account
    loginPhase.value = canBackendAccountLogin(account) ? 'choose' : 'complete'
    loginStatus.value = ''
    showSection('login')
  }

  function closeDetail(): void {
    navigationRevision++
    editing.reset()
    endLogin()
    error.value = ''
    section.value = null
    selectedId.value = undefined
  }

  function back(): void {
    const current = section.value
    if (!current || current === dialogRoot.value) {
      closeDetail()
      return
    }
    if (current === 'add') {
      showSection('accounts')
      return
    }
    if (current === 'platform') {
      showSection('add')
      return
    }
    showSection(current === 'details' ? 'accounts' : 'details')
  }

  function navigate(id: BackendAccountPathItem['id']): void {
    if (id === 'root') {
      showSection(dialogRoot.value)
    } else {
      if (id === 'accounts') selectedId.value = undefined
      showSection(id)
    }
  }

  const detailOpen = computed(() => section.value !== null)
  const isDialogRoot = computed(() => section.value === dialogRoot.value)

  const breadcrumbs = computed<BackendAccountPathItem[]>(() => {
    if (!section.value) return []
    const path: BackendAccountPathItem[] = [
      {
        id: 'root',
        label:
          dialogRoot.value === 'add' ? SECTION_TITLES.add : platformLabel(selectedPlatform.value),
      },
    ]
    if (section.value === 'add' || section.value === 'platform') {
      if (dialogRoot.value !== 'add') path.push({ id: 'add', label: SECTION_TITLES.add })
      if (section.value === 'platform')
        path.push({ id: 'platform', label: SECTION_TITLES.platform })
      return path
    }
    if (selectedAccount.value) path.push({ id: 'details', label: selectedAccount.value.name })
    if (!['accounts', 'details'].includes(section.value)) {
      path.push({ id: section.value, label: SECTION_TITLES[section.value] })
    }
    return path
  })

  const title = computed(() =>
    section.value === 'accounts'
      ? `${platformLabel(selectedPlatform.value)} · 账号管理`
      : section.value
        ? SECTION_TITLES[section.value]
        : '账号管理',
  )

  async function add(platformId: BackendAccountPlatformId, name: string): Promise<void> {
    if (busy.value) return
    if (!supportsPlatform(platformId)) {
      error.value = '暂不支持该音乐平台。'
      return
    }
    const validation = backendAccountNameError(runtime.accounts.value, platformId, name)
    if (validation) {
      error.value = validation
      return
    }
    showSection('add')
    const revision = navigationRevision
    busy.value = true
    error.value = ''
    try {
      await cleanupPromise
      if (disposed || revision !== navigationRevision) return
      const created = await runtime.createAccount({
        platformId,
        name: name.trim(),
        pending: true,
      })
      if (!disposed && revision === navigationRevision) {
        createName.value = ''
        selectLogin(created)
      } else if (created.pending) {
        await runtime.deleteAccount(created.id).catch(() => {})
      }
    } catch (cause) {
      if (!disposed) {
        error.value = formatAppErrorMessage(
          toAppErrorState(cause, 'invalid-input', '创建账号失败。'),
        )
      }
    } finally {
      if (!disposed) busy.value = false
    }
  }

  async function beginQr(): Promise<void> {
    const account = selectedAccount.value
    if (!account || busy.value) return
    clearPoll()
    error.value = ''
    qrImage.value = ''
    loginPhase.value = 'generating'
    loginStatus.value = '正在生成二维码…'
    const loginId = crypto.randomUUID()
    activeLoginId = loginId
    try {
      const started = await runtime.startQrLogin(account.id, loginId)
      if (disposed || activeLoginId !== loginId) return
      qrImage.value = await QRCode.toDataURL(started.qrContent, { width: 240, margin: 1 })
      loginPhase.value = 'waiting'
      loginStatus.value = '请使用平台手机客户端扫码并在手机上确认。'
      schedulePoll(account.id, loginId)
    } catch (cause) {
      if (disposed || activeLoginId !== loginId) return
      loginPhase.value = 'expired'
      const message = formatAppErrorMessage(
        toAppErrorState(cause, 'network-error', '生成登录二维码失败。'),
      )
      error.value = message
      loginStatus.value = message
    }
  }

  function schedulePoll(accountId: string, loginId: string): void {
    clearPoll()
    pollTimer = setTimeout(() => {
      void pollOnce(accountId, loginId)
    }, 2000)
  }

  async function pollOnce(accountId: string, loginId: string): Promise<void> {
    if (disposed || activeLoginId !== loginId || section.value !== 'login') return
    try {
      const result = await runtime.pollQrLogin(accountId, loginId)
      if (disposed || activeLoginId !== loginId || section.value !== 'login') return
      if (result.status === 'signed-in' && result.account) {
        clearPoll()
        activeLoginId = undefined
        loginAccount.value = result.account
        selectedId.value = result.account.id
        loginPhase.value = 'complete'
        loginStatus.value = '登录成功。'
        return
      }
      if (result.status === 'expired') {
        clearPoll()
        loginPhase.value = 'expired'
        loginStatus.value = '二维码已过期，请重新生成。'
        return
      }
      loginPhase.value = result.status === 'scanned' ? 'scanned' : 'waiting'
      loginStatus.value =
        result.status === 'scanned' ? '已扫码，请在手机客户端上确认登录。' : '等待扫码…'
      schedulePoll(accountId, loginId)
    } catch (cause) {
      if (disposed || activeLoginId !== loginId || section.value !== 'login') return
      clearPoll()
      loginPhase.value = 'expired'
      const message = formatAppErrorMessage(
        toAppErrorState(cause, 'network-error', '检查扫码状态失败。'),
      )
      error.value = message
      loginStatus.value = message
    }
  }

  function chooseMethod(): void {
    const account = selectedAccount.value
    const prevLoginId = activeLoginId
    clearPoll()
    activeLoginId = undefined
    qrImage.value = ''
    error.value = ''
    loginPhase.value = 'choose'
    loginStatus.value = ''
    if (account && prevLoginId) {
      void runtime.cancelQrLogin(account.id, prevLoginId).catch(() => {})
    }
  }

  async function saveName(account: BackendSourceAccount, nextName: string): Promise<void> {
    if (busy.value) return
    const validation = backendAccountNameError(
      runtime.accounts.value,
      account.platformId,
      nextName,
      account.id,
    )
    if (validation) {
      error.value = validation
      return
    }
    const current = section.value
    busy.value = true
    error.value = ''
    try {
      await runtime.updateAccount(account.id, { name: nextName.trim() })
      if (!disposed && section.value === current && selectedAccount.value?.id === account.id) {
        showSection('details')
      }
    } catch (cause) {
      if (!disposed) {
        error.value = formatAppErrorMessage(
          toAppErrorState(cause, 'storage-write-failed', '保存名称失败。'),
        )
      }
    } finally {
      if (!disposed) busy.value = false
    }
  }

  async function toggleEnabled(account: BackendSourceAccount): Promise<void> {
    if (busy.value) return
    busy.value = true
    error.value = ''
    try {
      await runtime.updateAccount(account.id, { enabled: !account.enabled })
    } catch (cause) {
      if (!disposed) {
        error.value = formatAppErrorMessage(
          toAppErrorState(cause, 'storage-write-failed', '更新账号状态失败。'),
        )
      }
    } finally {
      if (!disposed) busy.value = false
    }
  }

  async function checkAccount(account: BackendSourceAccount): Promise<void> {
    if (busy.value || checking.value || !account.enabled) return
    const runId = ++checkRunId
    checking.value = true
    checkingId.value = account.id
    error.value = ''
    try {
      const updated = await runtime.checkAccount(account.id)
      if (disposed || runId !== checkRunId) return
      const next = new Map(checkResults.value)
      next.set(account.id, {
        status: updated.state.login === 'signed-in' ? 'signed-in' : 'signed-out',
        message: updated.state.login === 'signed-in' ? '登录有效' : '登录已失效',
        checkedAtMs: Date.now(),
      })
      checkResults.value = next
    } catch (cause) {
      if (disposed || runId !== checkRunId) return
      const message = formatAppErrorMessage(toAppErrorState(cause, 'network-error', '检测未完成'))
      const next = new Map(checkResults.value)
      next.set(account.id, {
        status: 'unavailable',
        message: `检测未完成：${message}`,
        checkedAtMs: Date.now(),
      })
      checkResults.value = next
    } finally {
      if (!disposed && runId === checkRunId) {
        checking.value = false
        checkingId.value = undefined
      }
    }
  }

  async function checkAll(): Promise<void> {
    if (busy.value || checking.value) return
    const targets = savedAccounts.value.filter(
      (account) => account.enabled && supportsPlatform(account.platformId),
    )
    if (!targets.length) return
    const runId = ++checkRunId
    checking.value = true
    checkSummary.value = ''
    error.value = ''
    let valid = 0
    let expired = 0
    let failed = 0
    try {
      for (const account of targets) {
        if (disposed || runId !== checkRunId) return
        checkingId.value = account.id
        try {
          const updated = await runtime.checkAccount(account.id)
          if (disposed || runId !== checkRunId) return
          const ok = updated.state.login === 'signed-in'
          if (ok) valid++
          else expired++
          const next = new Map(checkResults.value)
          next.set(account.id, {
            status: ok ? 'signed-in' : 'signed-out',
            message: ok ? '登录有效' : '登录已失效',
            checkedAtMs: Date.now(),
          })
          checkResults.value = next
        } catch (cause) {
          if (disposed || runId !== checkRunId) return
          failed++
          const message = formatAppErrorMessage(
            toAppErrorState(cause, 'network-error', '检测未完成'),
          )
          const next = new Map(checkResults.value)
          next.set(account.id, {
            status: 'unavailable',
            message: `检测未完成：${message}`,
            checkedAtMs: Date.now(),
          })
          checkResults.value = next
        }
      }
      if (!disposed && runId === checkRunId) {
        checkSummary.value = `已检测 ${targets.length} 个账号：${valid} 个有效${expired ? `，${expired} 个失效` : ''}${failed ? `，${failed} 个未完成` : ''}。`
      }
    } finally {
      if (!disposed && runId === checkRunId) {
        checking.value = false
        checkingId.value = undefined
      }
    }
  }

  function cancelChecks(): void {
    checkRunId++
    checking.value = false
    checkingId.value = undefined
  }

  async function requestRemove(
    account: BackendSourceAccount,
    confirm: ConfirmAction,
  ): Promise<void> {
    if (
      busy.value ||
      checking.value ||
      disposed ||
      selectedAccount.value?.id !== account.id ||
      section.value !== 'details'
    ) {
      return
    }
    const revision = navigationRevision
    const confirmed = await confirm({
      title: '删除账号',
      message: [
        `确定删除账号“${account.name}”吗？`,
        '删除后将清理后端保存的加密 Cookie 凭证，并立即吊销相关播放句柄。',
        '已有歌曲、音乐列表和账号名称历史会保留；重新加载时将选择可用账号。',
      ].join('\n\n'),
      confirmLabel: '删除账号',
      tone: 'danger',
    })
    if (
      !confirmed ||
      disposed ||
      busy.value ||
      checking.value ||
      revision !== navigationRevision ||
      selectedAccount.value?.id !== account.id ||
      section.value !== 'details'
    ) {
      return
    }
    busy.value = true
    error.value = ''
    try {
      await runtime.deleteAccount(account.id)
      if (!disposed && section.value === 'details' && selectedId.value === account.id) {
        endLogin(false)
        selectedId.value = undefined
        showSection('accounts')
      }
    } catch (cause) {
      if (!disposed) {
        removeNotice.show(
          formatAppErrorMessage(toAppErrorState(cause, 'storage-write-failed', '删除账号失败。')),
        )
      }
    } finally {
      if (!disposed) busy.value = false
    }
  }

  function close(): void {
    open.value = false
    closeDetail()
    cancelChecks()
  }

  onScopeDispose(() => {
    disposed = true
    editing.dispose()
    endLogin()
    cancelChecks()
  })

  return {
    get platforms() {
      return platforms.value
    },
    platformLabel,
    accounts: savedAccounts,
    allAccounts: runtime.accounts,
    open,
    busy,
    error,
    removeNotice,
    section,
    detailOpen,
    isDialogRoot,
    title,
    breadcrumbs,
    addPlatform,
    selectedPlatform,
    createName,
    nameDraft,
    editing,
    selectedAccount,
    loginAccount,
    loginPhase,
    loginStatus,
    qrImage,
    checking,
    checkingId,
    checkSummary,
    checkResults,
    startAdd,
    selectPlatform,
    choosePlatform,
    selectAccountDetail,
    selectLogin,
    showSection,
    navigate,
    back,
    closeDetail,
    close,
    add,
    beginQr,
    chooseMethod,
    saveName,
    toggleEnabled,
    checkAccount,
    checkAll,
    cancelChecks,
    requestRemove,
  }
}

export type BackendAccountSettingsController = ReturnType<typeof useBackendAccountSettings>
