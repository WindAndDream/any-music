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
        remote: fileURLToPath(new URL('./remote.html', import.meta.url)),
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
      jsdom: { url: 'https://example.test/music/', storageQuota: 32_768 },
    },
  },
})
