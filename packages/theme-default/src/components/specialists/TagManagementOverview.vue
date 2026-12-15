<script setup lang="ts">
import AppIcon from '@any-music/ui/components/AppIcon.vue'
import type { TagManagementPresentation } from '@any-music/ui/theme'

import ClassicCollectionSurface from '../library/ClassicCollectionSurface.vue'
import TagEntitySwitch from './TagEntitySwitch.vue'

defineProps<{ editor: TagManagementPresentation; mobileLayout?: boolean }>()
defineSlots<{ default(): unknown }>()
</script>

<template>
  <ClassicCollectionSurface :detail="false" :empty="!editor.state.tagOptions.length">
    <template #controls>
      <div class="tag-management__actions">
        <TagEntitySwitch
          :kind="editor.state.entityKind"
          :compact="mobileLayout"
          @change="editor.actions.setEntityKind"
        />
        <button
          class="tag-management__create"
          type="button"
          aria-haspopup="dialog"
          @click="editor.actions.beginCreate"
        >
          <AppIcon name="plus" :size="16" />创建
        </button>
      </div>
    </template>
    <slot />
  </ClassicCollectionSurface>
</template>
