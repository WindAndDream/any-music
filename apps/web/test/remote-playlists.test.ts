import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import type { App } from 'vue'

import RemotePlaylists from '../src/features/remote-playlists/RemotePlaylists.vue'

let target: HTMLDivElement
let app: App

beforeEach(() => {
  vi.stubGlobal('isSecureContext', true)
  target = document.createElement('div')
  document.body.append(target)
  app = createApp(RemotePlaylists)
  app.mount(target)
})

afterEach(() => {
  app.unmount()
  target.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('connects, creates a private playlist and drops session data on disconnect', async () => {
  const fetch = vi.fn()
  fetch.mockResolvedValueOnce(Response.json({ playlists: [], canCreate: true }))
  fetch.mockResolvedValueOnce(
    Response.json({ playlist: { id: 'playlist:created', name: '远程测试', createdAtMs: 1000 } }),
  )
  vi.stubGlobal('fetch', fetch)
  enter('input[type=password]', 'fixture-bearer')
  await submit()
  await vi.waitFor(() => expect(target.textContent).toContain('还没有远程歌单'))
  enter('input', '远程测试')
  await submit()
  await vi.waitFor(() => expect(target.querySelector('li')?.textContent).toContain('远程测试'))
  const [url, request] = fetch.mock.calls[1]!
  expect(String(url)).toBe('https://example.test/music/api/v1/playlists')
  expect(request).toMatchObject({
    method: 'POST',
    body: JSON.stringify({ name: '远程测试', description: '' }),
    credentials: 'omit',
    redirect: 'error',
  })
  expect(request.headers.get('Authorization')).toBe('Bearer fixture-bearer')
  target.querySelector<HTMLButtonElement>('button[type=button]')!.click()
  await nextTick()
  expect(target.textContent).not.toContain('远程测试')
  expect(target.querySelector<HTMLInputElement>('input[type=password]')?.value).toBe('')
  expect(Object.entries(localStorage).some(([, value]) => value.includes('fixture-bearer'))).toBe(
    false,
  )
})

it('ignores a response from the disconnected actor and hides creation for a reader', async () => {
  let resolvePending!: (response: Response) => void
  const pending = new Promise<Response>((resolve) => {
    resolvePending = resolve
  })
  const fetch = vi
    .fn()
    .mockReturnValueOnce(pending)
    .mockResolvedValueOnce(Response.json({ playlists: [], canCreate: false }))
  vi.stubGlobal('fetch', fetch)
  enter('input[type=password]', 'first-subject')
  await submit()
  target.querySelector<HTMLButtonElement>('button[type=button]')!.click()
  await nextTick()
  expect(fetch.mock.calls[0]?.[1].signal.aborted).toBe(true)
  enter('input[type=password]', 'second-subject')
  await submit()
  resolvePending(
    Response.json({
      playlists: [{ id: 'playlist:old', name: '迟到的旧歌单', createdAtMs: 1000 }],
      canCreate: true,
    }),
  )
  await vi.waitFor(() => expect(target.textContent).toContain('还没有远程歌单'))
  expect(target.textContent).not.toContain('迟到的旧歌单')
  expect(target.textContent).not.toContain('创建歌单')
})

it('lists and creates local SQLite playlists without a bearer', async () => {
  app.unmount()
  const readStorage = vi.spyOn(Storage.prototype, 'getItem')
  const writeStorage = vi.spyOn(Storage.prototype, 'setItem')
  const fetch = vi.fn()
  fetch.mockResolvedValueOnce(Response.json({ playlists: [], canCreate: true }))
  fetch.mockResolvedValueOnce(
    Response.json({ playlist: { id: 'playlist:created', name: 'P-LOCAL', createdAtMs: 1000 } }),
  )
  vi.stubGlobal('fetch', fetch)
  app = createApp(RemotePlaylists, { local: true })
  app.mount(target)

  await vi.waitFor(() => expect(target.textContent).toContain('还没有本机歌单'))
  expect(target.querySelector('input[type=password]')).toBeNull()
  enter('input', 'P-LOCAL')
  await submit()
  await vi.waitFor(() => expect(target.querySelector('li')?.textContent).toContain('P-LOCAL'))
  expect(fetch.mock.calls.map(([, request]) => request.method)).toEqual(['GET', 'POST'])
  for (const [, request] of fetch.mock.calls) {
    expect(request.headers.has('Authorization')).toBe(false)
    expect(request.mode).toBe('same-origin')
  }
  expect(readStorage).not.toHaveBeenCalled()
  expect(writeStorage).not.toHaveBeenCalled()
})

function enter(selector: string, value: string) {
  const input = target.querySelector<HTMLInputElement>(selector)!
  input.value = value
  input.dispatchEvent(new Event('input', { bubbles: true }))
}

async function submit() {
  target
    .querySelector('form')!
    .dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }))
  await nextTick()
}
