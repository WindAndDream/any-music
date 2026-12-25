import { fileURLToPath } from 'node:url'

import vue from '@vitejs/plugin-vue'
import { defineConfig, loadEnv } from 'vite'
import monkey from 'vite-plugin-monkey'

import {
  themeComponentId,
  themeStyleResources,
  themeBundleAudit,
} from '../../scripts/vite/theme-style-resources.ts'
import { userscriptBundleBoundary } from './scripts/userscript-bundle-boundary.ts'

const workspaceRoot = fileURLToPath(new URL('../..', import.meta.url))
const sourceRoot = fileURLToPath(new URL('./src', import.meta.url))
const appEnvironments = ['dev', 'staging', 'prod'] as const

function validateEnvironment(mode: string): void {
  if (!appEnvironments.some((environment) => environment === mode)) {
    throw new Error(`不支持环境模式 "${mode}"，请使用 dev、staging 或 prod。`)
  }

  const env = loadEnv(mode, workspaceRoot, 'VITE_')
  if (env.VITE_APP_ENV !== mode) {
    throw new Error(`.env.${mode} 中的 VITE_APP_ENV 必须为 "${mode}"。`)
  }
  if (env.VITE_APP_DEBUG !== 'true' && env.VITE_APP_DEBUG !== 'false') {
    throw new Error(`.env.${mode} 中的 VITE_APP_DEBUG 必须为 "true" 或 "false"。`)
  }
}

export default defineConfig(({ mode }) => {
  validateEnvironment(mode)

  return {
    envDir: workspaceRoot,
    resolve: {
      alias: {
        '@': sourceRoot,
      },
    },
    optimizeDeps: {
      exclude: ['vite-plugin-monkey/dist/client'],
    },
    plugins: [
      userscriptBundleBoundary(),
      vue({
        features: {
          componentIdGenerator: (filename) =>
            themeComponentId(workspaceRoot, filename, 'userscript'),
        },
      }),
      themeStyleResources(workspaceRoot, 'userscript'),
      themeBundleAudit(workspaceRoot, 'userscript'),
      monkey({
        entry: 'src/main.ts',
        userscript: {
          name: 'Any Music',
          namespace: 'https://github.com/any-music',
          description: '连接统一 Rust 后端的跨平台 Any Music 用户脚本',
          match: ['*://*/*'],
          noframes: true,
          grant: [
            'GM_getValue',
            'GM_setValue',
            'GM_deleteValue',
            'GM.getValue',
            'GM.setValue',
            'GM.deleteValue',
            'GM_xmlhttpRequest',
          ],
          'run-at': 'document-start',
          // 支持连接本机 Rust 后端（127.0.0.1 / localhost）及用户自托管的公网 HTTPS 后端域名。
          connect: ['127.0.0.1', 'localhost', '*'],
        },
        build: {
          fileName: 'any-music.user.js',
          systemjs: 'inline',
          cssSideEffects: `(css)=>{const key='__ANY_MUSIC_SHADOW_STYLE_STATE_V1__';const state=globalThis[key]??=(globalThis[key]={cssTexts:[]});state.cssTexts.push(css);if(state.root){const style=document.createElement('style');style.dataset.amGeneratedStyle='';style.textContent=css;state.root.append(style)}}`,
        },
      }),
    ],
  }
})
