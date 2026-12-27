import {
  createAppErrorState,
  formatAppErrorMessage,
  toAppErrorState,
  type AppErrorState,
} from '@any-music/core'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { computed, effectScope, nextTick, shallowRef } from 'vue'

import type { BackendStartupAlert } from '../src/platform/backend-session-store'
import { useBackendSyncErrorToast } from '../src/vue'

const scopes: ReturnType<typeof effectScope>[] = []

beforeEach(() => {
  vi.useFakeTimers()
})

afterEach(() => {
  scopes.splice(0).forEach((scope) => scope.stop())
  vi.useRealTimers()
})

function createInvalidTrackSourceError(): AppErrorState {
  return createAppErrorState('invalid-input', '曲目来源标识无效。')
}

function createHarness() {
  const isConnected = shallowRef(true)
  const startupAlert = shallowRef<BackendStartupAlert | undefined>(undefined)
  const syncErrorState = shallowRef<AppErrorState | undefined>(undefined)
  const syncErrorMessage = computed(() =>
    syncErrorState.value ? formatAppErrorMessage(syncErrorState.value) : '',
  )
  const scope = effectScope()
  scopes.push(scope)
  const toast = scope.run(() =>
    useBackendSyncErrorToast({
      isConnected,
      startupAlert,
      syncErrorState,
      syncErrorMessage,
    }),
  )!
  return { isConnected, startupAlert, syncErrorState, syncErrorMessage, toast, scope }
}

describe('useBackendSyncErrorToast', () => {
  it('auto-dismisses AM-1001 sync errors after 5 seconds and pauses while hovered or focused', async () => {
    const { syncErrorState, toast } = createHarness()

    syncErrorState.value = createInvalidTrackSourceError()
    await nextTick()
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    vi.advanceTimersByTime(4000)
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    toast.setPaused(true)
    vi.advanceTimersByTime(10_000)
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    toast.setPaused(false)
    vi.advanceTimersByTime(999)
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    vi.advanceTimersByTime(1)
    expect(toast.message.value).toBeUndefined()
  })

  it('re-shows when a new identical error occurs after cooldown without extending active toasts', async () => {
    const { syncErrorState, toast } = createHarness()

    syncErrorState.value = createInvalidTrackSourceError()
    await nextTick()
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    // Repeated failures while showing must not keep extending the toast indefinitely.
    vi.advanceTimersByTime(4500)
    syncErrorState.value = createInvalidTrackSourceError()
    await nextTick()
    vi.advanceTimersByTime(500)
    expect(toast.message.value).toBeUndefined()

    // Wait out exit + cooldown (240ms + 600ms), then a fresh error object can notify again.
    vi.advanceTimersByTime(840)
    syncErrorState.value = createInvalidTrackSourceError()
    await nextTick()
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    vi.advanceTimersByTime(5000)
    expect(toast.message.value).toBeUndefined()
  })

  it('dismisses immediately when sync recovers, disconnects, or startup alert appears', async () => {
    const { isConnected, startupAlert, syncErrorState, toast } = createHarness()

    syncErrorState.value = createInvalidTrackSourceError()
    await nextTick()
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    syncErrorState.value = undefined
    await nextTick()
    expect(toast.message.value).toBeUndefined()

    syncErrorState.value = createInvalidTrackSourceError()
    await nextTick()
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    isConnected.value = false
    await nextTick()
    expect(toast.message.value).toBeUndefined()

    isConnected.value = true
    await nextTick()
    expect(toast.message.value).toBe('曲目来源标识无效。（错误码：AM-1001）')

    startupAlert.value = {
      reason: 'unreachable',
      targetUrl: 'http://127.0.0.1:8787',
      endpointMode: 'managed-local',
      title: '后端接口不可达',
      message: '无法连接后端接口',
      error: toAppErrorState(new Error('Failed to fetch'), 'network-error'),
    }
    await nextTick()
    expect(toast.message.value).toBeUndefined()
  })
})
