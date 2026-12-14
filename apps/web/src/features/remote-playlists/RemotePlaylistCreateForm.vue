<script setup lang="ts">
import { shallowRef } from 'vue'

import type { RemotePlaylistInput } from '../../platform/remote-playlist-api'

const props = defineProps<{
  busy: boolean
  create: (input: RemotePlaylistInput) => Promise<boolean>
}>()

const name = shallowRef('')
const description = shallowRef('')

async function submit() {
  if (await props.create({ name: name.value, description: description.value })) {
    name.value = ''
    description.value = ''
  }
}
</script>

<template>
  <form @submit.prevent="submit">
    <label>
      歌单名称
      <input v-model="name" required maxlength="80" :disabled="busy" />
    </label>
    <label>
      简介（可选）
      <textarea v-model="description" maxlength="500" :disabled="busy" rows="2"></textarea>
    </label>
    <button type="submit" :disabled="busy || !name.trim()">创建歌单</button>
  </form>
</template>
