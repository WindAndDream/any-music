import { toAppErrorState } from '@any-music/core'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, shallowRef } from 'vue'

import type { BackendStartupAlert } from '../../src/platform/backend-session-store'
import { BackendStartupAlertToast } from '../../src/vue'

function createAlert(overrides: Partial<BackendStartupAlert> = {}): BackendStartupAlert {
  return {
    reason: 'unreachable',
    targetUrl: 'https://cloud.example.com',
    endpointMode: 'custom',
    title: '后端接口不可达',
    message: '无法连接后端接口 https://cloud.example.com，请检查网络、服务状态或地址配置。',
    error: toAppErrorState(new Error('Failed to fetch'), 'network-error'),
    ...overrides,
  }
}

let mountedApp: ReturnType<typeof createApp> | undefined

afterEach(() => {
  mountedApp?.unmount()
  mountedApp = undefined
  document.body.innerHTML = ''
})

describe('BackendStartupAlertToast', () => {
  it('renders nothing inside the alert region when alert is undefined', () => {
    const root = document.createElement('div')
    document.body.append(root)
    mountedApp = createApp({
      render: () => h(BackendStartupAlertToast, { alert: undefined }),
    })
    mountedApp.mount(root)

    const liveRegion = root.querySelector('[role="alert"]')
    expect(liveRegion).not.toBeNull()
    expect(root.querySelector('.backend-startup-alert__card')).toBeNull()
  })

  it.each([
    ['local-backend-stopped', 'warning'],
    ['auth-expired', 'warning'],
    ['unreachable', 'error'],
    ['invalid-endpoint', 'error'],
    ['timeout', 'error'],
  ] as const)('maps failure reason %s to %s tone and emits actions', async (reason, tone) => {
    const root = document.createElement('div')
    document.body.append(root)
    const onRetry = vi.fn()
    const onOpenSettings = vi.fn()
    const onDismiss = vi.fn()
    const busy = shallowRef(false)
    const alert = shallowRef<BackendStartupAlert | undefined>(createAlert({ reason }))

    mountedApp = createApp({
      render: () =>
        h(BackendStartupAlertToast, {
          alert: alert.value,
          busy: busy.value,
          onRetry,
          onOpenSettings,
          onDismiss,
        }),
    })
    mountedApp.mount(root)

    const card = root.querySelector<HTMLElement>('.backend-startup-alert__card')
    expect(card).not.toBeNull()
    expect(card!.dataset.tone).toBe(tone)
    expect(card!.dataset.reason).toBe(reason)
    expect(card!.dataset.targetUrl).toBe('https://cloud.example.com')
    expect(card!.textContent).toContain('后端接口不可达')
    expect(card!.textContent).toContain('https://cloud.example.com')
    // Message already contains targetUrl, so URL code pill is not duplicated.
    expect(root.querySelector('.backend-startup-alert__url')).toBeNull()

    const buttons = [...root.querySelectorAll<HTMLButtonElement>('button')]
    expect(buttons.map((button) => button.textContent?.trim())).toEqual([
      '重试',
      '修改接口',
      '关闭',
    ])

    buttons[0]!.click()
    buttons[1]!.click()
    buttons[2]!.click()
    expect(onRetry).toHaveBeenCalledTimes(1)
    expect(onOpenSettings).toHaveBeenCalledTimes(1)
    expect(onDismiss).toHaveBeenCalledTimes(1)

    busy.value = true
    await nextTick()
    expect(card!.getAttribute('aria-busy')).toBe('true')
    expect(buttons[0]!.disabled).toBe(true)
    expect(buttons[0]!.textContent?.trim()).toBe('正在重试…')
    expect(buttons[1]!.disabled).toBe(false)
    expect(buttons[2]!.disabled).toBe(false)
  })

  it('displays targetUrl explicitly when message omits the URL', () => {
    const root = document.createElement('div')
    document.body.append(root)
    mountedApp = createApp({
      render: () =>
        h(BackendStartupAlertToast, {
          alert: createAlert({
            targetUrl: 'https://custom.example.com/api',
            message: '后端连接失败。',
          }),
        }),
    })
    mountedApp.mount(root)

    const urlCode = root.querySelector('.backend-startup-alert__url')
    expect(urlCode?.textContent).toBe('https://custom.example.com/api')
  })
})
