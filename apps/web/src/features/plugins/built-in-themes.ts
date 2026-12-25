import tagCss from '@any-music/plugin-tag-management/styles?inline'
import type { ThemeApplicationComposition } from '@any-music/plugin-ui-vue/trusted'
import { descriptor as classic } from '@any-music/theme-default'
import classicCss from '@any-music/theme-default/styles?inline'
import { definition as classicRoot } from '@any-music/theme-default/vue'
import sharedCss from '@any-music/ui/styles?inline'
import classicSfcCss from 'virtual:any-music-theme-styles/default'
import hostSfcCss from 'virtual:any-music-theme-styles/host'

export const webThemes = [classic] as const
export const protectedStyles = sharedCss + hostSfcCss + tagCss
const fallback = {
  descriptor: classic,
  loaded: { definition: classicRoot, css: protectedStyles + classicCss + classicSfcCss },
}
export const webThemeComposition: ThemeApplicationComposition = {
  fallback,
  themes: [{ descriptor: classic, load: async () => fallback.loaded }],
}
