import { createApp } from 'vue'

import RemotePlaylists from './features/remote-playlists/RemotePlaylists.vue'

import './styles/remote.css'

const local = location.hostname === '127.0.0.1' && location.pathname === '/local-playlists.html'
if (local) document.title = '本机 SQLite 歌单 · Any Music'
createApp(RemotePlaylists, { local }).mount('#app')
