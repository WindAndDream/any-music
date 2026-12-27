import { fileURLToPath } from 'node:url'

import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vitest/config'

const sourceRoot = fileURLToPath(new URL('./src', import.meta.url))
const vuePlugin = vue()
const vueTransform = vuePlugin.transform
const vueLoad = vuePlugin.load

// Compile client event handlers for Node component tests, matching apps/tauri/vitest.config.ts.
vuePlugin.transform = {
  ...(typeof vueTransform === 'object' ? vueTransform : {}),
  handler(code, id, options) {
    const handler = typeof vueTransform === 'function' ? vueTransform : vueTransform?.handler
    return handler?.call(this, code, id, {
      ...options,
      moduleType: options?.moduleType ?? 'js',
      ssr: false,
    })
  },
}
vuePlugin.load = {
  ...(typeof vueLoad === 'object' ? vueLoad : {}),
  handler(id, options) {
    const handler = typeof vueLoad === 'function' ? vueLoad : vueLoad?.handler
    return handler?.call(this, id, { ...options, ssr: false })
  },
}

/** 正式 Userscript 单元测试不加载脚本元数据，避免 test 模式触发构建环境校验。 */
export default defineConfig({
  plugins: [vuePlugin],
  resolve: {
    alias: {
      '@': sourceRoot,
    },
  },
  test: {
    environment: 'node',
    // 包级 test 目录镜像 src 职责层级，平台 DOM 测试按文件提供最小浏览器替身。
    include: ['test/**/*.test.ts'],
  },
})
