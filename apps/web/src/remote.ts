import { createApp } from 'vue'

import { resolveLegacyEntryTarget } from './features/server-connection/legacy-redirect'
import LegacyEntryGuide from './features/server-connection/LegacyEntryGuide.vue'

import './styles/remote.css'

const target = resolveLegacyEntryTarget(location)
document.title = target.isLocal ? '本机 SQLite 工作台 · Any Music' : '远程服务端连接 · Any Music'
createApp(LegacyEntryGuide, { target }).mount('#app')
