import { fileURLToPath } from 'node:url'

import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vitest/config'

import { themeComponentId, themeStyleResources } from '../../scripts/vite/theme-style-resources.ts'

const workspaceRoot = fileURLToPath(new URL('../..', import.meta.url))

export default defineConfig({
  base: './',
  build: {
    rolldownOptions: {
      input: {
        local: fileURLToPath(new URL('./index.html', import.meta.url)),
      },
    },
  },
  plugins: [
    vue({
      features: {
        componentIdGenerator: (filename) => themeComponentId(workspaceRoot, filename, 'web'),
      },
    }),
    themeStyleResources(workspaceRoot, 'web'),
  ],
  test: {
    environment: 'jsdom',
    environmentOptions: {
      jsdom: { url: 'http://127.0.0.1:8787/', storageQuota: 32_768 },
    },
  },
})
