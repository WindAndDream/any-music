<script setup lang="ts">
import MusicSourceWorkbench from '@any-music/music-workbench/components/music-sources/MusicSourceWorkbench.vue'
</script>

<template>
  <MusicSourceWorkbench presentation="embedded" network-summary="浏览器同源访问">
    <template #network-settings>
      <p role="status">Web 版通过浏览器访问同源测试曲目。</p>
    </template>
  </MusicSourceWorkbench>
</template>
