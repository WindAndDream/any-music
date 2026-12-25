<script setup lang="ts">
import { onMounted } from 'vue'

import type { LegacyEntryTarget } from './legacy-redirect'

const { target, navigate = (href: string) => window.location.replace(href) } = defineProps<{
  target: LegacyEntryTarget
  navigate?: (href: string) => void
}>()

onMounted(() => {
  if (target.shouldAutoRedirect) {
    navigate(target.targetHref)
  }
})
</script>

<template>
  <main class="legacy-guide">
    <section class="legacy-guide__card">
      <h1>
        {{
          target.isLocal
            ? '本机 SQLite 入口已合并至 Classic 工作台'
            : '远程歌单入口已合并至 Classic 工作台'
        }}
      </h1>
      <p>
        {{
          target.isLocal
            ? '本机 SQLite 歌单、曲目与播放功能已统一接入 Classic 工作台，正在为您跳转。'
            : '远程自托管服务已统一接入 Classic 工作台；请在工作台的「设置 → 服务端连接」中输入访问令牌，正在为您跳转。'
        }}
      </p>
      <a class="legacy-guide__link" :href="target.targetHref">立即打开 Classic 工作台</a>
    </section>
  </main>
</template>
