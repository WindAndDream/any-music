export { default as BackendAccountSettingsOverlay } from './components/BackendAccountSettingsOverlay.vue'
export { default as BackendAccountSettingsPanel } from './components/BackendAccountSettingsPanel.vue'
export { default as BackendAccountSwitchDialog } from './components/BackendAccountSwitchDialog.vue'
export { default as BackendConnectionPanel } from './components/BackendConnectionPanel.vue'
export { default as BackendStartupAlertToast } from './components/BackendStartupAlertToast.vue'
export {
  backendAccountNameError,
  backendAccountStatusText,
  backendPlatformSummary,
  canBackendAccountLogin,
  isBackendAccountSignedIn,
  useBackendAccountSettings,
  type BackendAccountCheckResult,
  type BackendAccountPathItem,
  type BackendAccountSection,
  type BackendAccountSettingsController,
  type BackendLoginPhase,
} from './platform/use-backend-account-settings'
export { useBackendSyncErrorToast } from './platform/use-backend-sync-error-toast'
