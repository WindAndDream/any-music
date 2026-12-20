<script setup lang="ts">
import type { MusicPlaylist } from '@any-music/core'
import AppIcon from '@any-music/ui/components/AppIcon.vue'
import MusicListEmptyState from '@any-music/ui/components/music-sources/MusicListEmptyState.vue'
import TrackCardGrid from '@any-music/ui/components/music-sources/TrackCardGrid.vue'
import { playlistEditorErrorMessage, usePresentationContinuity } from '@any-music/ui/library'
import type { PresentationContinuitySnapshot, UiThemeFeatureMap } from '@any-music/ui/theme'
import { computed, defineAsyncComponent, shallowRef, useTemplateRef } from 'vue'

import type { ClassicVirtualTrackGridAdapter } from '../../composables/classic-virtual-track-grid'
import { useClassicPlaylistOverview } from '../../composables/use-classic-playlist-overview'
import { usePresentationActivity } from '../../composables/use-presentation-activity'
import CatalogDisplayModeDialog from '../music-sources/CatalogDisplayModeDialog.vue'
import ClassicPageOverlays from '../overlays/ClassicPageOverlays.vue'
import ClassicCollectionControls from './ClassicCollectionControls.vue'
import ClassicCollectionSurface from './ClassicCollectionSurface.vue'
import ClassicPlaylistTile from './ClassicPlaylistTile.vue'
import PlaylistOverviewFilters from './PlaylistOverviewFilters.vue'
import PlaylistOverviewOperator from './PlaylistOverviewOperator.vue'

const ClassicPlaylistVirtualGrid = defineAsyncComponent(
  () => import('./ClassicPlaylistVirtualGrid.vue'),
)
const props = defineProps<{
  feature: UiThemeFeatureMap['playlists']
  scrollElement: HTMLElement | null
  suspended?: boolean
  editingId?: string
}>()
const emit = defineEmits<{ open: [id: string]; create: []; details: [id: string] }>()
const grid = useTemplateRef<HTMLElement>('grid')
const virtualized = import.meta.env.MODE === 'dev'
const virtual =
  useTemplateRef<
    Pick<
      ClassicVirtualTrackGridAdapter,
      'createGeometry' | 'retainItem' | 'focusItem' | 'continuity'
    >
  >('virtual')
const {
  state,
  collection,
  ids,
  compact,
  displayOpen,
  modalOpen,
  reorder,
  busy,
  error,
  available,
  removeSelected,
  downloadSelected,
} = useClassicPlaylistOverview(props, grid, {
  autoScrollElement: virtualized ? () => props.scrollElement : undefined,
  get createGeometry() {
    return virtual.value?.createGeometry
  },
  get retainItem() {
    return virtual.value?.retainItem
  },
  get focusItem() {
    return virtual.value?.focusItem
  },
})
const continuity = usePresentationContinuity({
  element: grid,
  region: 'playlist:overview',
  scrollElement: () => props.scrollElement,
  revision: collection.filters,
  waitForDelegate: () => virtualized && collection.visible.value.length > 0,
  delegate: () => virtual.value?.continuity,
})
defineExpose({
  captureOverview(id: string): PresentationContinuitySnapshot | undefined {
    const snapshot = continuity.capture()
    return snapshot && { ...snapshot, focus: { itemKey: id, controlKey: `playlist:${id}:open` } }
  },
  restoreOverview: continuity.restore,
  focusEntry: (id: string, signal: AbortSignal) =>
    continuity.restore({ focus: { itemKey: id, controlKey: `playlist:${id}:open` } }, signal),
})
function tileProps(playlist: MusicPlaylist, index: number) {
  return {
    playlist,
    index,
    tags: state.value.customTagsByPlaylistId?.get(playlist.id),
    coverUrl: playlist.coverId ? state.value.coverUrls[playlist.coverId] : undefined,
    dragging: reorder.draggedId.value === playlist.id,
    selectable: collection.operatorOpen.value,
    selected: collection.selectedIds.value.has(playlist.id),
  }
}
const tileEvents = {
  select: collection.select,
  open: (id: string) => emit('open', id),
  details: (id: string) => emit('details', id),
  press: reorder.startTrackPress,
  shift: (id: string, direction: -1 | 1) => reorder.shift('track', id, direction),
  cancelDrag: reorder.clearDrag,
}
const filterCount = computed(() => {
  const { keyword, trackCountRanges, tags, tagsDormant, cover } = collection.filters.value
  return (
    Number(Boolean(keyword.trim())) +
    trackCountRanges.length +
    (tagsDormant ? 0 : tags.length) +
    cover.length
  )
})
const importInput = useTemplateRef<HTMLInputElement>('importInput')
const controls = useTemplateRef<HTMLElement>('controls')
const pickingImport = shallowRef(false)
const importMessage = shallowRef('')
const importError = shallowRef('')
const offsetElements = computed(() =>
  [controls.value, grid.value?.parentElement].filter((element) => element != null),
)
const activity = usePresentationActivity()
async function runImport(file?: File) {
  if (!file || !available() || state.value.transferBusy) return
  const current = activity.checkpoint()
  importError.value = ''
  importMessage.value = ''
  try {
    await props.feature.actions.importFile(file)
    if (current()) importMessage.value = '歌单已导入。'
  } catch (cause) {
    if (current()) importError.value = playlistEditorErrorMessage(cause)
  }
}
async function importPlaylist(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  await runImport(file)
}
async function triggerImport() {
  if (!available() || state.value.transferBusy || pickingImport.value) return
  const pick = props.feature.actions.pickImportFile
  if (!pick) {
    importInput.value?.click()
    return
  }
  const current = activity.checkpoint()
  pickingImport.value = true
  importError.value = ''
  importMessage.value = ''
  try {
    const file = await pick()
    if (current() && file) await runImport(file)
  } catch (cause) {
    if (current()) importError.value = playlistEditorErrorMessage(cause)
  } finally {
    if (current()) pickingImport.value = false
  }
}
</script>

<template>
  <ClassicCollectionSurface :detail="false" :empty="!collection.visible.value.length">
    <template #controls>
      <div ref="controls" class="playlist-overview__controls">
        <div
          class="playlist-overview__actions"
          :class="{ 'playlist-overview__actions--compact': compact }"
        >
          <button
            type="button"
            class="playlist-overview__import"
            :disabled="!available() || state.transferBusy || pickingImport"
            @click="triggerImport"
          >
            <AppIcon name="arrow-down" :size="16" />{{
              state.transferBusy || pickingImport ? '处理中…' : '导入歌单'
            }}
          </button>
          <input
            v-if="!feature.actions.pickImportFile"
            ref="importInput"
            hidden
            type="file"
            accept=".json,application/json"
            aria-label="选择歌单 JSON 文件"
            @change="importPlaylist"
          />
          <button
            type="button"
            class="playlist-overview__create"
            aria-haspopup="dialog"
            :disabled="!available()"
            @click="emit('create')"
          >
            <AppIcon name="plus" :size="16" />创建
          </button>
        </div>
        <p v-if="importMessage" role="status">{{ importMessage }}</p>
        <p v-if="importError" class="playlist-overview__error" role="alert">{{ importError }}</p>
      </div>
    </template>
    <MusicListEmptyState
      v-if="!collection.visible.value.length"
      icon="playlist"
      :title="state.playlists.length ? '没有匹配的歌单' : '还没有歌单'"
      focus-title
      >{{
        state.playlists.length
          ? '调整筛选条件，找到想听的歌单。'
          : '创建歌单收集喜欢的音乐，或导入已有的 JSON 歌单文件。'
      }}</MusicListEmptyState
    >
    <!-- Keep the measurement root mounted for empty/filter states as well. -->
    <div ref="grid" class="playlist-overview__grid">
      <ClassicPlaylistVirtualGrid
        v-if="virtualized && collection.visible.value.length"
        ref="virtual"
        :playlists="collection.visible.value"
        :state="state"
        :scroll-element="scrollElement"
        :offset-elements="offsetElements"
        :revision="collection.filters.value"
        :editing-id="editingId"
        :animate="!reorder.isSettling.value && !reorder.draggedId.value"
        :get-reorder-style="reorder.getItemStyle"
      >
        <template #default="{ playlist, index }">
          <ClassicPlaylistTile
            v-bind="tileProps(playlist, index)"
            v-on="tileEvents"
            virtual-placement
          />
        </template>
      </ClassicPlaylistVirtualGrid>
      <TrackCardGrid
        v-else-if="collection.visible.value.length"
        :display-mode="state.displayMode"
        :mobile-columns="state.mobileColumns"
        :item-keys="ids"
        :animate="!reorder.isSettling.value"
      >
        <div
          v-for="(playlist, index) in collection.visible.value"
          :key="playlist.id"
          class="list__cell playlist-overview__cell"
          :class="{ 'playlist-overview__cell--dragging': reorder.draggedId.value === playlist.id }"
          data-queue-drop-kind="track"
          :data-queue-drop-id="playlist.id"
        >
          <ClassicPlaylistTile
            v-bind="tileProps(playlist, index)"
            v-on="tileEvents"
            :get-reorder-style="reorder.getItemStyle"
          />
        </div>
      </TrackCardGrid>
    </div>
    <p v-if="error" role="alert">{{ error }}</p>
    <ClassicPageOverlays :modal-open="modalOpen">
      <template #toolbar>
        <ClassicCollectionControls
          :selected-count="collection.selected.value.length"
          :total-count="collection.visible.value.length"
          :operator-open="collection.operatorOpen.value"
          :filter-count="filterCount"
          can-display
          :icon-only-display="compact"
          :disabled="!available()"
          display-label="选择歌单展示方式"
          filter-label="筛选歌单"
          @filter="collection.draft.value = { ...collection.filters.value }"
          @operator="collection.operatorOpen.value = !collection.operatorOpen.value"
          @display="displayOpen = true"
        />
      </template>
      <CatalogDisplayModeDialog
        subject="歌单"
        :open="displayOpen"
        :display-mode="state.displayMode"
        :mobile-columns="state.mobileColumns"
        :suspended="!available()"
        @close="displayOpen = false"
        @update-display-mode="feature.actions.setDisplayMode"
        @update-mobile-columns="feature.actions.setMobileColumns"
      />
      <PlaylistOverviewFilters
        v-model:draft="collection.draft.value"
        :playlists="state.playlists"
        :custom-tags-by-playlist-id="state.customTagsByPlaylistId"
        :result-count="collection.preview.value.length"
        :total-count="state.playlists.length"
        :disabled="!available()"
        @apply="collection.applyFilters"
      />

      <template #operator>
        <PlaylistOverviewOperator
          :open="collection.operatorOpen.value"
          :suspended="modalOpen || !available()"
          :selected-count="collection.selected.value.length"
          :visible-count="collection.visible.value.length"
          :track-count="collection.selectedTrackIds.value.length"
          :all-selected="collection.allSelected.value"
          :download-busy="Boolean(state.downloadBusy || busy)"
          @close="collection.operatorOpen.value = false"
          @toggle-all="collection.toggleAll"
          @enqueue="feature.actions.enqueue(collection.selectedTrackIds.value)"
          @download="downloadSelected"
          @remove="removeSelected"
        />
      </template>
    </ClassicPageOverlays>
  </ClassicCollectionSurface>
</template>

<style scoped lang="scss">
@use '../../styles/collection-chrome';

.playlist-overview__controls {
  display: flex;
  flex-direction: column;
}
.playlist-overview__actions {
  @include collection-chrome.toolbar-divider;
  display: flex;
  justify-content: flex-end;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--am-space-2);
  margin-block-end: var(--am-space-4);
}
.playlist-overview__error {
  color: var(--am-color-danger);
}
.playlist-overview__actions button {
  display: inline-flex;
  box-sizing: border-box;
  block-size: 44px;
  align-items: center;
  justify-content: center;
  gap: var(--am-space-2);
  padding: 0 var(--am-space-3);
  border: 1px solid var(--am-color-border);
  border-radius: var(--am-radius-control);
  background: var(--am-color-surface);
  color: var(--am-color-text);
  font: 650 var(--am-font-size-xs) var(--am-font-family);
  white-space: nowrap;
  cursor: pointer;
}
.playlist-overview__actions button:is(:hover, :focus-visible):not(:disabled) {
  background: var(--am-color-surface-hover);
}
.playlist-overview__actions .playlist-overview__create {
  border-color: var(--am-color-primary);
  color: var(--am-color-on-primary);
  background: var(--am-color-primary);
}
.playlist-overview__actions .playlist-overview__create:is(:hover, :focus-visible):not(:disabled) {
  background: color-mix(in srgb, var(--am-color-primary) 90%, var(--am-color-text));
}
.playlist-overview__actions button:focus-visible {
  outline: var(--am-focus-ring);
  outline-offset: var(--am-focus-offset);
}
.playlist-overview__actions button:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
@media (prefers-reduced-motion: no-preference) {
  .playlist-overview__actions .app-icon {
    transform-origin: center;
    transition: transform var(--am-motion-slow) var(--am-ease-emphasized);
  }
  .playlist-overview__import:is(:hover, :focus-visible):not(:disabled) .app-icon {
    transform: translateY(2px) scale(1.12);
  }
  .playlist-overview__create:is(:hover, :focus-visible):not(:disabled) .app-icon {
    transform: rotate(90deg) scale(1.15);
  }
}
.playlist-overview__actions--compact {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
.playlist-overview__actions--compact button {
  min-inline-size: 0;
  inline-size: 100%;
  block-size: 44px;
}
.playlist-overview__cell {
  /* Slot content owns its sizing scope; tile queries follow each card's actual width. */
  container: am-track-card / inline-size;
  position: relative;
  display: grid;
  min-inline-size: 0;
}
.playlist-overview__cell--dragging {
  z-index: 2;
}
</style>
