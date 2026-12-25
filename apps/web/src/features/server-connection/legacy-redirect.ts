export interface LegacyEntryTarget {
  isLocal: boolean
  targetHref: string
  shouldAutoRedirect: boolean
}

export function resolveLegacyEntryTarget(
  url: Pick<Location, 'hostname' | 'pathname' | 'search'>,
): LegacyEntryTarget {
  const isLocal = url.hostname === '127.0.0.1' && url.pathname === '/local-playlists.html'
  const params = new URLSearchParams(url.search)
  return {
    isLocal,
    targetHref: isLocal ? './index.html' : './index.html?connect=remote',
    shouldAutoRedirect: params.get('stay') !== '1',
  }
}
