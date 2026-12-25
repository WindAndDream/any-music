import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const dependencies = vi.hoisted(() => ({
  connect: vi.fn<() => Promise<boolean>>(),
  dispose: vi.fn<() => void>(),
  configure: vi.fn(),
  createPinia: vi.fn(),
  disposePinia: vi.fn(),
  mount: vi.fn(),
  unmount: vi.fn(),
  appUnmount: vi.fn(),
}))

vi.mock('pinia', () => ({
  createPinia: dependencies.createPinia,
  disposePinia: dependencies.disposePinia,
}))
vi.mock('../src/App.vue', () => ({ default: {} }))
vi.mock('../src/platform/configure-userscript-workbench', () => ({
  configureUserscriptWorkbench: dependencies.configure,
  createUserscriptBackendSession: () => ({
    connect: dependencies.connect,
    dispose: dependencies.dispose,
  }),
}))
vi.mock('../src/platform/dom/mount-userscript-app', () => ({
  mountUserscriptApp: dependencies.mount,
}))
vi.mock('../src/features/plugins/built-in-themes', () => ({
  builtInThemes: {},
  protectedStyles: 'host-css',
}))

import { mountExpandedUserscriptApp } from '../src/bootstrap-userscript-app'
import type { UserscriptAppMountTarget } from '../src/platform/dom/mount-userscript-launcher'

const target = { host: { isConnected: true } } as unknown as UserscriptAppMountTarget

beforeEach(() => {
  vi.resetAllMocks()
  dependencies.connect.mockResolvedValue(true)
  dependencies.createPinia.mockReturnValue({})
  dependencies.mount.mockReturnValue({
    app: { unmount: dependencies.appUnmount },
    host: target.host,
    unmount: dependencies.unmount,
  })
})

afterEach(() => vi.unstubAllGlobals())

describe('expanded userscript backend lifecycle', () => {
  it('connects to backend before mounting and disposes cleanly on unmount', async () => {
    const mounted = await mountExpandedUserscriptApp(target)
    expect(dependencies.connect).toHaveBeenCalledOnce()
    expect(dependencies.configure).toHaveBeenCalledOnce()
    expect(dependencies.mount).toHaveBeenCalledOnce()
    expect(dependencies.dispose).not.toHaveBeenCalled()

    mounted!.unmount()
    mounted!.unmount()
    expect(dependencies.unmount).toHaveBeenCalledOnce()
    expect(dependencies.disposePinia).toHaveBeenCalledOnce()
    expect(dependencies.dispose).toHaveBeenCalledOnce()
  })

  it('auto-opens connection panel when local/cloud backend is not reachable', async () => {
    dependencies.connect.mockResolvedValue(false)
    await mountExpandedUserscriptApp(target)
    expect(dependencies.mount).toHaveBeenCalledWith(
      expect.objectContaining({
        rootProps: expect.objectContaining({ autoOpenConnection: true }),
      }),
      target,
    )
  })

  it('disposes session if mount returns undefined', async () => {
    dependencies.mount.mockReturnValue(undefined)
    expect(await mountExpandedUserscriptApp(target)).toBeUndefined()
    expect(dependencies.dispose).toHaveBeenCalledOnce()
    expect(dependencies.disposePinia).toHaveBeenCalledOnce()
  })
})
