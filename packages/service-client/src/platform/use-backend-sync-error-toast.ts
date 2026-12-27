import type { AppErrorState } from '@any-music/core'
import { useToastNotice } from '@any-music/ui'
import { computed, watch, type Ref } from 'vue'

import type { BackendStartupAlert } from './backend-session-store'

interface BackendSyncErrorToastSession {
  readonly isConnected?: Readonly<Ref<boolean>>
  readonly startupAlert?: Readonly<Ref<BackendStartupAlert | undefined>>
  readonly syncErrorMessage?: Readonly<Ref<string>>
  readonly syncErrorState?: Readonly<Ref<AppErrorState | undefined>>
}

interface UseBackendSyncErrorToastOptions {
  durationMs?: number
  cooldownMs?: number
}

/** 已连接后端的同步错误顶部提示：默认 5 秒自动收回，悬停或聚焦时暂停计时。 */
export function useBackendSyncErrorToast(
  session: BackendSyncErrorToastSession | undefined,
  options: UseBackendSyncErrorToastOptions = {},
) {
  const toast = useToastNotice({
    durationMs: options.durationMs ?? 5000,
    cooldownMs: options.cooldownMs,
  })
  const activeMessage = computed(() =>
    session?.isConnected?.value && !session.startupAlert?.value
      ? (session.syncErrorMessage?.value ?? '')
      : '',
  )

  watch(
    [activeMessage, () => session?.syncErrorState?.value],
    ([message]) => {
      if (message) toast.show(message)
      else toast.dismiss()
    },
    { immediate: true },
  )

  return toast
}
