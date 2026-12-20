import { AppError } from '@any-music/core'
import type { LocalFileKind } from '@any-music/music-workbench'
import { invoke } from '@tauri-apps/api/core'

interface PickedLocalFilePayload {
  name: string
  mimeType: string
  bytesBase64: string
}

function decodeBase64(value: string): Uint8Array<ArrayBuffer> {
  const binary = atob(value)
  const bytes = new Uint8Array(new ArrayBuffer(binary.length))
  for (let index = 0; index < binary.length; index++) bytes[index] = binary.charCodeAt(index)
  return bytes
}

/** Open the native desktop file picker; paths stay in Rust and only bounded bytes cross IPC. */
export async function pickNativeLocalFile(kind: LocalFileKind): Promise<File | null> {
  const picked = await invoke<PickedLocalFilePayload | null>('pick_local_file', { kind }).catch(
    (cause: unknown) => {
      throw new AppError(
        'invalid-input',
        typeof cause === 'string' && cause ? cause : '无法选择本地文件，请重试。',
        { cause },
      )
    },
  )
  if (!picked) return null
  return new File([decodeBase64(picked.bytesBase64)], picked.name, { type: picked.mimeType })
}
