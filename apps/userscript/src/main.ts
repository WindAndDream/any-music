import { installHostShortcutCaptureGuard } from './platform/dom/keyboard-event-boundary'
import {
  mountUserscriptLauncher,
  USERSCRIPT_HOST_TAG_NAME,
} from './platform/dom/mount-userscript-launcher'

const HOST_CAPTURE_SHORTCUT_CODES = new Set(['KeyA', 'KeyD'])

// 必须在 document-start 抢先于宿主页安装已知冲突快捷键；非 Any Music 事件保持透明。
installHostShortcutCaptureGuard(window, {
  hostTagName: USERSCRIPT_HOST_TAG_NAME,
  shortcutCodes: HOST_CAPTURE_SHORTCUT_CODES,
})

mountVisibleLauncher()

/** 在全部 HTTP(S) 顶层页面提供原生入口，完整应用只在用户首次展开后执行。 */
function mountVisibleLauncher(): void {
  mountLauncherIntoDocument()
  if (!document.documentElement)
    document.addEventListener('DOMContentLoaded', mountLauncherIntoDocument, { once: true })
}

/** 延迟回调保持无捕获，document-start 尚无根节点时不会反复创建闭包。 */
function mountLauncherIntoDocument(): void {
  if (!document.documentElement) return
  mountUserscriptLauncher({
    loadExpandedApp: async (target) => {
      const { mountExpandedUserscriptApp } = await import('./bootstrap-userscript-app')
      return mountExpandedUserscriptApp(target)
    },
  })
}
