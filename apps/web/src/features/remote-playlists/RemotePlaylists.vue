<script setup lang="ts">
import { onMounted, shallowRef } from 'vue'

import RemotePlaylistCreateForm from './RemotePlaylistCreateForm.vue'
import { useRemotePlaylists } from './use-remote-playlists'

const props = defineProps<{ local?: boolean }>()
const { playlists, busy, connected, canCreate, error, connect, disconnect, create } =
  useRemotePlaylists()
const input = shallowRef('')

onMounted(() => {
  if (props.local) void connect()
})

function submitToken() {
  const token = input.value.trim()
  input.value = ''
  if (token) void connect(token)
}
</script>

<template>
  <main class="remote-playlists">
    <header>
      <h1>{{ local ? '本机 SQLite 歌单' : '远程歌单' }}</h1>
      <a href="./index.html">打开本地工作台</a>
    </header>

    <template v-if="local">
      <button v-if="!connected && !busy" type="button" @click="connect()">重新读取</button>
    </template>
    <form v-else-if="!connected && !busy" autocomplete="off" @submit.prevent="submitToken">
      <label>
        服务访问令牌
        <input v-model="input" type="password" autocomplete="off" required spellcheck="false" />
      </label>
      <button type="submit" :disabled="!input.trim()">连接</button>
    </form>
    <button v-else type="button" @click="disconnect">断开连接</button>

    <p v-if="error" role="alert">{{ error }}</p>
    <p v-if="busy" role="status">{{ connected ? '正在保存…' : '正在连接…' }}</p>
    <template v-if="connected">
      <RemotePlaylistCreateForm v-if="canCreate" :busy="busy" :create="create" />
      <ul v-if="playlists.length" :aria-label="local ? '本机 SQLite 歌单' : '我的远程歌单'">
        <li v-for="playlist in playlists" :key="playlist.id">
          <strong>{{ playlist.name }}</strong>
          <p v-if="playlist.description">{{ playlist.description }}</p>
        </li>
      </ul>
      <p v-else>{{ local ? '还没有本机歌单。' : '还没有远程歌单。' }}</p>
    </template>
  </main>
</template>
