import { AppError } from '@any-music/core'
import type { StableValueStorage } from '@any-music/music-workbench'

const KEY_PREFIX = 'any-music:web:'

export const webStorage: StableValueStorage = {
  read<T>(key: string, fallback?: T): T | undefined {
    try {
      const stored = window.localStorage.getItem(KEY_PREFIX + key)
      return stored === null ? fallback : JSON.parse(stored)
    } catch (cause) {
      throw new AppError('storage-read-failed', '无法读取浏览器中的 Any Music 数据。', { cause })
    }
  },
  write(key, value) {
    try {
      window.localStorage.setItem(KEY_PREFIX + key, JSON.stringify(value))
    } catch (cause) {
      throw new AppError('storage-write-failed', '无法保存 Any Music 数据到浏览器。', { cause })
    }
  },
  remove(key) {
    try {
      window.localStorage.removeItem(KEY_PREFIX + key)
    } catch (cause) {
      throw new AppError('storage-write-failed', '无法清理浏览器中的 Any Music 数据。', { cause })
    }
  },
}

/** Isolated in-memory storage used when disconnected in remote-service mode. */
export function createEphemeralMemoryStorage(): StableValueStorage {
  const entries = new Map<string, string>()
  return {
    read<T>(key: string, fallback?: T): T | undefined {
      const raw = entries.get(key)
      return raw === undefined ? fallback : (JSON.parse(raw) as T)
    },
    write(key, value) {
      entries.set(key, JSON.stringify(value))
    },
    remove(key) {
      entries.delete(key)
    },
  }
}
