import { AppError } from '@any-music/core'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const host = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: host.invoke }))

import { pickNativeLocalFile } from '../../src/platform/pick-local-file'

describe('pickNativeLocalFile', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('invokes pick_local_file and reconstructs a File from bounded base64 bytes', async () => {
    const content = '{"format":"any-music-playlist"}'
    host.invoke.mockResolvedValue({
      name: 'favorites.json',
      mimeType: 'application/json',
      bytesBase64: Buffer.from(content, 'utf8').toString('base64'),
    })

    const file = await pickNativeLocalFile('playlist-json')

    expect(host.invoke).toHaveBeenCalledExactlyOnceWith('pick_local_file', {
      kind: 'playlist-json',
    })
    expect(file).toBeInstanceOf(File)
    expect(file?.name).toBe('favorites.json')
    expect(file?.type).toBe('application/json')
    expect(await file?.text()).toBe(content)
  })

  it('returns null when the user cancels the native dialog', async () => {
    host.invoke.mockResolvedValue(null)
    await expect(pickNativeLocalFile('playlist-cover')).resolves.toBeNull()
  })

  it('wraps native errors into AppError with the localized message', async () => {
    host.invoke.mockRejectedValue('封面图片大小需在 5 MB 以内。')

    await expect(pickNativeLocalFile('playlist-cover')).rejects.toThrow(AppError)
    await expect(pickNativeLocalFile('playlist-cover')).rejects.toThrow(
      '封面图片大小需在 5 MB 以内。',
    )
  })
})
