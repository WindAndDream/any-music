import { createWorkbenchModuleDirectory } from '@any-music/music-workbench'
import { createTagManagementModule } from '@any-music/plugin-tag-management'
import { createBackendSourceModules } from '@any-music/service-client'

import { builtInUiThemes } from './built-in-theme-directory'

export const builtInFeatureModules = [
  ...createBackendSourceModules('userscript'),
  createTagManagementModule('userscript'),
]
export const loadTagManagement = () => import('@any-music/plugin-tag-management/vue')
export const builtInWorkbenchModules = createWorkbenchModuleDirectory(
  'userscript',
  builtInFeatureModules,
  builtInUiThemes,
)

export { builtInUiThemes } from './built-in-theme-directory'
