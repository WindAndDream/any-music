import { createPinia } from 'pinia'
import { createApp } from 'vue'

import App from './App.vue'
import { configureWebWorkbench } from './platform/configure-web-workbench'

export function mountWebWorkbench(target: HTMLElement) {
  configureWebWorkbench()
  const app = createApp(App).use(createPinia())
  app.config.throwUnhandledErrorInProduction = true
  app.mount(target)
  return app
}
