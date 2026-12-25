import { fetchHealth, type ProbeHealthOptions, type ServerRuntimeMode } from '../api/health'

export type WebRuntimeMode = 'standalone' | ServerRuntimeMode

export interface DetectedRuntimeMode {
  mode: WebRuntimeMode
  schemaVersion?: number
}

/**
 * Probe `./api/v1/health` on the current origin to distinguish standalone static
 * hosting from loopback `--local` mode and hosted remote Bearer deployments.
 */
export async function detectRuntimeMode(
  options: ProbeHealthOptions = {},
): Promise<DetectedRuntimeMode> {
  try {
    const health = await fetchHealth(options)
    return {
      mode: health.mode,
      schemaVersion: health.schemaVersion,
    }
  } catch {
    return { mode: 'standalone' }
  }
}
