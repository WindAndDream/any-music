import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import type { App } from 'vue'

import { mountWebWorkbench } from '../src/app/mount-workbench'

const playlistName = 'Web 测试歌单'
const trackTitle = '同源测试曲目'
const trackId = 'web-test:audio:tone'
const libraryKey = 'any-music:web:local-library:v1'
let app: App | undefined
let target: HTMLElement

beforeEach(() => {
  localStorage.clear()
  target = document.createElement('div')
  document.body.append(target)
  vi.stubGlobal('matchMedia', () => Object.assign(new EventTarget(), { matches: false }))
  vi.spyOn(HTMLMediaElement.prototype, 'load').mockImplementation(() => {})
  vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {})
  // Classic's virtual lists need a measured viewport in the DOM test environment.
  vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(1_000)
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(600)
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(
    new DOMRect(0, 0, 1_000, 120),
  )
})

afterEach(() => {
  app?.unmount()
  app = undefined
  target.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

async function waitForElement<T extends Element>(selector: string): Promise<T> {
  return vi.waitFor(() => {
    const surface = target.querySelector('[data-am-theme-host] > div')?.shadowRoot
    const element = surface?.querySelector<T>(selector)
    expect(element, selector).toBeTruthy()
    return element!
  })
}

async function click(selector: string) {
  const button = await waitForElement<HTMLButtonElement>(selector)
  expect(button.disabled, selector).toBe(false)
  button.click()
  await nextTick()
}

async function enter(selector: string, value: string) {
  const input = await waitForElement<HTMLInputElement>(selector)
  input.value = value
  input.dispatchEvent(new Event('input', { bubbles: true }))
  await nextTick()
}

function collectShadowText(root: ParentNode): string {
  const texts: string[] = []
  const walk = (node: ParentNode) => {
    if (node.textContent) texts.push(node.textContent)
    for (const el of node.querySelectorAll('*')) {
      if (el.shadowRoot) walk(el.shadowRoot)
    }
  }
  walk(root)
  return texts.join('\n')
}

async function mount() {
  app = mountWebWorkbench(target)
  await waitForElement('[data-am-ui-theme="default"]')
}

async function createPlaylist() {
  await click('[data-am-focus-key="navigation:playlists"]')
  await click('.playlist-overview__create')
  await enter('input[placeholder="给歌单起个名字"]', playlistName)
  await click('.playlist-editor__primary')
  await waitForElement(`[aria-label^="打开歌单 ${playlistName}，0 首歌曲"]`)
}

async function discoverTrack() {
  await click('[data-am-focus-key="navigation:catalog"]')
  await click('.catalog-drawers__discover')
  await enter('#am-source-search', '同源测试')
  await click('#am-source-search-panel button[type="submit"]')
  await click('.catalog-card__view')
  await waitForElement(`[aria-label="打开《${trackTitle}》的操作"]`)
}

async function pickPlaylist() {
  await click(`[aria-label="打开《${trackTitle}》的操作"]`)
  const addPlaylist = await waitForElement<HTMLElement>('.track-actions-dialog__option strong')
  const options = addPlaylist
    .closest('[role="dialog"]')!
    .querySelectorAll<HTMLButtonElement>('.track-actions-dialog__option')
  const button = Array.from(options).find((option) => option.textContent?.includes('添加歌单'))
  expect(button).toBeDefined()
  button!.click()
  await click(`[aria-label="选择歌单 ${playlistName}"]`)
}

async function remount() {
  app?.unmount()
  app = undefined
  await mount()
}

it('plays the same-origin track through Classic and restores its playlist after remount', async () => {
  const fetch = vi.fn()
  vi.stubGlobal('fetch', fetch)
  const play = vi
    .spyOn(HTMLMediaElement.prototype, 'play')
    .mockImplementation(function (this: HTMLMediaElement) {
      Object.defineProperty(this, 'paused', { value: false, configurable: true })
      this.dispatchEvent(new Event('play'))
      this.dispatchEvent(new Event('playing'))
      return Promise.resolve()
    })
  await mount()
  expect(collectShadowText(target)).not.toContain('无需登录')
  await createPlaylist()
  await discoverTrack()
  expect(collectShadowText(target)).not.toContain('加载后显示账号')
  expect(collectShadowText(target)).not.toContain('无需登录')
  await waitForElement('[data-am-focus-key="track:web-test:audio:high-tone:play"]')
  await click(`[data-am-focus-key="track:${trackId}:play"]`)
  const audio = target.querySelector('audio')!
  await vi.waitFor(() => expect(audio.src).toMatch(/test-track\.wav$/))
  expect(new URL(audio.src).origin).toBe(location.origin)
  expect(play).not.toHaveBeenCalled()
  Object.defineProperties(audio, {
    readyState: { value: 1 },
    duration: { value: 2 },
  })
  audio.dispatchEvent(new Event('loadedmetadata'))
  expect(play).toHaveBeenCalledOnce()
  expect(fetch).not.toHaveBeenCalled()
  await waitForElement('button[aria-label="暂停"]')

  await pickPlaylist()
  await click('.playlist-picker__submit')
  const saved = localStorage.getItem(libraryKey)!
  expect(JSON.parse(saved).playlists).toEqual([
    expect.objectContaining({ name: playlistName, trackIds: [trackId] }),
  ])
  expect(JSON.stringify(Object.entries(localStorage))).not.toContain('test-track.wav')

  await remount()
  await click('[data-am-focus-key="navigation:playlists"]')
  await click(`[aria-label^="打开歌单 ${playlistName}，1 首歌曲"]`)
  await waitForElement(`[aria-label="打开《${trackTitle}》的操作"]`)
})

it('creates, edits and restores Classic playlists using only Web storage', async () => {
  const otherEntries = {
    'any-music:tauri:product:v2': JSON.stringify({ marker: 'desktop-fixture' }),
    'any-music:userscript:product-data:commit': JSON.stringify({ marker: 'manager-fixture' }),
    'local-library:v1': JSON.stringify({ marker: 'unscoped-fixture' }),
  }
  for (const [key, value] of Object.entries(otherEntries)) localStorage.setItem(key, value)
  const read = vi.spyOn(Storage.prototype, 'getItem')
  const write = vi.spyOn(Storage.prototype, 'setItem')
  const fetch = vi.fn()
  vi.stubGlobal('fetch', fetch)

  await mount()
  expect(read.mock.calls.map(([key]) => key)).toContain(libraryKey)
  await createPlaylist()
  const created = JSON.parse(localStorage.getItem(libraryKey)!).playlists[0]
  expect(created).toMatchObject({ name: playlistName, trackIds: [] })

  const renamed = '已改名的 Web 测试歌单'
  await click(`[aria-label^="打开歌单 ${playlistName}，0 首歌曲"]`)
  await click('[aria-label="歌单信息"]')
  await click('[data-playlist-field="name"]')
  await enter('input[placeholder="给歌单起个名字"]', renamed)
  await click('.playlist-editor__primary')
  expect(JSON.parse(localStorage.getItem(libraryKey)!).playlists).toEqual([
    expect.objectContaining({ id: created.id, name: renamed, trackIds: [] }),
  ])

  await remount()
  await click('[data-am-focus-key="navigation:playlists"]')
  await waitForElement(`[aria-label^="打开歌单 ${renamed}，0 首歌曲"]`)

  expect(write.mock.calls.map(([key]) => key)).toContain(libraryKey)
  expect(
    [...read.mock.calls, ...write.mock.calls].every(([key]) => key.startsWith('any-music:web:')),
  ).toBe(true)
  expect(
    Object.fromEntries(
      Object.entries(localStorage).filter(([key]) => !key.startsWith('any-music:web:')),
    ),
  ).toEqual(otherEntries)
  expect(fetch).not.toHaveBeenCalled()
})

it('reports a localStorage quota failure and restores the last saved playlist', async () => {
  await mount()
  await createPlaylist()
  await discoverTrack()
  await pickPlaylist()
  const previous = localStorage.getItem(libraryKey)
  const used = Object.entries(localStorage).reduce(
    (size, [key, value]) => size + key.length + value.length,
    0,
  )
  const fillerKey = 'test-quota-filler'
  localStorage.setItem(fillerKey, 'x'.repeat(32_768 - used - fillerKey.length))
  await click('.playlist-picker__submit')
  const alert = await waitForElement('[role="alert"].app-toast .app-toast__message')
  expect(alert.textContent).toContain('AM-5002')
  expect(alert.textContent).toContain('无法保存 Any Music 数据到浏览器。')
  expect(localStorage.getItem(libraryKey)).toBe(previous)

  app?.unmount()
  app = undefined
  localStorage.removeItem(fillerKey)
  await mount()
  await click('[data-am-focus-key="navigation:playlists"]')
  await waitForElement(`[aria-label^="打开歌单 ${playlistName}，0 首歌曲"]`)
})
