<script setup lang="ts">
import CollectionGrid from '@any-music/ui/components/CollectionGrid.vue'
import MusicListEmptyState from '@any-music/ui/components/music-sources/MusicListEmptyState.vue'
import type { UiThemeFeatureMap } from '@any-music/ui/theme'
import { computed } from 'vue'

import type { useClassicHistory } from '../../composables/use-classic-history'
import QueuePlatformGroup from '../music-sources/QueuePlatformGroup.vue'
import QueuePlatformHeading from '../music-sources/QueuePlatformHeading.vue'
import QueueViewControls from '../music-sources/QueueViewControls.vue'
import TrackRow from '../music-sources/TrackRow.vue'
import ClassicCollectionSurface from './ClassicCollectionSurface.vue'
import ClassicResultView from './ClassicResultView.vue'
import ClassicTrackResultGrid from './ClassicTrackResultGrid.vue'
import { formatHistoryRecord } from './history-record-presentation'

const props = defineProps<{
  feature: UiThemeFeatureMap['history']
  presentation: ReturnType<typeof useClassicHistory>
  overlayTarget: HTMLElement | null
}>()
const { history, navigation, filtered, activePlatform } = props.presentation
const groups = computed(() => props.presentation.groups.value.filter(({ count }) => count > 0))
type HistoryRow = (typeof history.visible.value)[number]
const entryId = ({ entry }: HistoryRow) => entry.id
const selected = computed(() => new Set(history.selectedIds.value))
const continuityRegion = computed(() =>
  activePlatform.value ? `history:platform:${activePlatform.value.id}` : 'history:flat',
)
function contentGeneration({ entry, track }: HistoryRow) {
  const state = props.feature.state
  return JSON.stringify([
    entry,
    track,
    state.customNamesByTrackId.get(track.id),
    state.customTagsByTrackId.get(track.id),
    state.platformNames.get(track.source.pluginId),
  ])
}
const intro = computed(() =>
  history.arrangement.value === 'platform'
    ? '勾选音乐源批量操作播放记录，点击平台卡片查看历史。'
    : '回顾听过的音乐，每次播放都会单独记录。',
)
</script>

<template>
  <ClassicCollectionSurface
    title="播放历史"
    count-unit="条"
    :total-count="history.rows.value.length"
    :intro="intro"
    :mobile-layout="feature.state.mobileLayout"
    :detail="Boolean(activePlatform)"
    :empty="!history.visible.value.length"
  >
    <template #controls>
      <QueueViewControls
        collection-title="播放历史"
        flat-label="全部记录"
        platform-hint="按音乐平台查看播放记录"
        :arrangement-mode="history.arrangement.value"
        :display-mode="history.displayMode.value"
        :mobile-columns="history.mobileColumns.value"
        :overlay-target="overlayTarget"
        :suspended="feature.availability.status !== 'available' || history.draft.value !== null"
        hide-display
        @update-arrangement-mode="history.setArrangement"
        @update-display-mode="history.displayMode.value = $event"
        @update-mobile-columns="history.mobileColumns.value = $event"
        @modal-open-change="presentation.contentDisplayOpen.value = $event"
      >
        <template v-if="activePlatform" #default="{ openDisplay }">
          <QueuePlatformHeading
            collection-title="播放历史"
            count-unit="条"
            :name="activePlatform.name"
            :total-count="activePlatform.totalCount"
            :visible-count="history.visible.value.length"
            :filtered="filtered"
            :is-custom="activePlatform.isCustom"
            :mobile-layout="feature.state.mobileLayout"
            hide-display
            @back="navigation.back"
            @display="openDisplay"
          />
        </template>
      </QueueViewControls>
    </template>
    <div
      class="listen-queue__results"
      :class="{ 'listen-queue__results--empty': !history.visible.value.length }"
    >
      <ClassicResultView
        class="listen-queue__list"
        :view-key="history.arrangement.value"
        :reverse="history.arrangement.value === 'flat'"
        @before-leave="presentation.deactivateLeavingView"
      >
        <MusicListEmptyState
          v-if="!history.visible.value.length"
          icon="history"
          :title="history.rows.value.length ? '没有匹配的播放记录' : '还没有播放历史'"
          focus-title
        >
          {{
            history.rows.value.length
              ? '调整筛选条件，找到想听的音乐。'
              : '播放喜欢的音乐后，在这里回顾每一次聆听。'
          }}
        </MusicListEmptyState>
        <CollectionGrid
          v-else-if="history.arrangement.value === 'platform' && !activePlatform"
          class="listen-queue__groups"
          :data-display-mode="history.displayMode.value"
          :data-mobile-columns="history.mobileColumns.value"
        >
          <QueuePlatformGroup
            :selectable="history.operatorOpen.value"
            v-for="group in groups"
            :key="group.id"
            :platform-id="group.id"
            :name="group.name"
            :count="group.count"
            :total-count="group.totalCount"
            :filtered="filtered"
            :is-custom="group.isCustom"
            :dragging="false"
            history-records
            :selected="group.selectedCount === group.count"
            :indeterminate="group.selectedCount > 0 && group.selectedCount < group.count"
            @open="navigation.open(group.id)"
            @select="history.togglePlatform(group.id)"
          />
        </CollectionGrid>
        <ClassicTrackResultGrid
          v-else
          :items="history.visible.value"
          :item-key="entryId"
          :content-generation="contentGeneration"
          :display-mode="history.displayMode.value"
          :mobile-columns="history.mobileColumns.value"
          :item-style="feature.state.itemStyle"
          :scroll-element="presentation.viewport.value"
          :continuity-region="continuityRegion"
          :reset-key="history.filters.value"
          :popover-key="presentation.actionOpenerId.value"
          animate
        >
          <template #default="{ item: { entry, track }, virtualPlacement }">
            <div
              class="history-record list__cell"
              :class="{ 'history-record--virtual': virtualPlacement }"
              :data-am-continuity-item="entry.id"
            >
              <TrackRow
                :selectable="history.operatorOpen.value"
                :track="track"
                :custom-tags="feature.state.customTagsByTrackId.get(track.id)"
                :active="track.id === feature.state.currentTrackId"
                :invalid="feature.state.invalidTrackIds.includes(track.id)"
                :favorite="feature.state.favoriteTrackIds.includes(track.id)"
                :download-busy="Boolean(feature.state.downloadBusy)"
                :selected="selected.has(entry.id)"
                :display-mode="history.displayMode.value"
                :context-label="
                  feature.state.platformNames.get(track.source.pluginId) ?? track.source.pluginId
                "
                :trailing-meta="formatHistoryRecord(entry)"
                :focus-id="entry.id"
                :selection-description="`${feature.state.customNamesByTrackId.get(track.id) ?? track.title} 的${formatHistoryRecord(entry)}记录`"
                @select="history.select(entry.id)"
                @play="presentation.play(track.id)"
                @favorite="feature.actions.toggleFavorite(track.id)"
                @download="feature.actions.download([track.id])"
                @show-actions="presentation.showActions(entry.id)"
              />
            </div>
          </template>
        </ClassicTrackResultGrid>
      </ClassicResultView>
    </div>
  </ClassicCollectionSurface>
</template>

<style scoped>
.history-record {
  container: am-track-card / inline-size;
  display: grid;
  min-inline-size: 0;
}
/* VirtualGridCell already owns the am-track-card inline-size container; avoid double containment. */
.history-record--virtual {
  container: none;
}
</style>
