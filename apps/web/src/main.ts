import { formatAppErrorMessage, toAppErrorState } from '@any-music/core'

import { protectedStyles } from './features/plugins/built-in-themes'
import { mountWebWorkbench } from './mount-web-workbench'
import { showBrowserOwnershipPreflight } from './platform/ownership-preflight'

import './styles/app.css'

const target = document.querySelector<HTMLElement>('#app')!

if (!showBrowserOwnershipPreflight(target, location)) {
  try {
    const hostStyles = document.createElement('style')
    hostStyles.dataset.amHostStyles = ''
    hostStyles.textContent = protectedStyles
    document.head.append(hostStyles)
    mountWebWorkbench(target)
  } catch (cause) {
    const error = toAppErrorState(cause, 'unknown')
    const notice = document.createElement('p')
    notice.role = 'alert'
    notice.textContent = `Any Music 启动失败：${formatAppErrorMessage(error)}`
    const retry = document.createElement('button')
    retry.textContent = '重试'
    retry.addEventListener('click', () => location.reload())
    target.replaceChildren(notice, retry)
  }
}
