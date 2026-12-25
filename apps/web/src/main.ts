import { formatAppErrorMessage, toAppErrorState } from '@any-music/core'

import { bootstrapWebWorkbench } from './app/mount-workbench'
import { protectedStyles } from './features/plugins/built-in-themes'
import { showBrowserOwnershipPreflight } from './platform/ownership-preflight'

import './styles/app.css'

const target = document.querySelector<HTMLElement>('#app')!

function renderStartupError(cause: unknown): void {
  const error = toAppErrorState(cause, 'unknown')
  const notice = document.createElement('p')
  notice.role = 'alert'
  notice.textContent = `Any Music 启动失败：${formatAppErrorMessage(error)}`
  const retry = document.createElement('button')
  retry.textContent = '重试'
  retry.addEventListener('click', () => location.reload())
  target.replaceChildren(notice, retry)
}

if (!showBrowserOwnershipPreflight(target, location)) {
  const hostStyles = document.createElement('style')
  hostStyles.dataset.amHostStyles = ''
  hostStyles.textContent = protectedStyles
  document.head.append(hostStyles)

  void bootstrapWebWorkbench(target).catch(renderStartupError)
}
