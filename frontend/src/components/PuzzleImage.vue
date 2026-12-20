<script setup lang="ts">
import type { PuzzleKind } from '../types'
import { ZButton } from '@codex-proxy/ui'
import { ZoomIn, ZoomOut } from '@lucide/vue'
import { onMounted, ref } from 'vue'
import { api, errorText } from '../api'

const props = defineProps<{ kind: PuzzleKind }>()
const captions = {
  puzzle: '题图 · 花园壁画',
  solution: '参考拼合图',
  rp040: '题图 · RP040 v3',
}
const src = ref('')
const error = ref('')
const zoom = ref(false)
async function load() {
  error.value = ''
  try {
    src.value = await api.image(props.kind)
  }
  catch (e) {
    error.value = errorText(e)
  }
}
onMounted(load)
</script>

<template>
  <figure class="min-w-0">
    <figcaption class="mb-2 flex items-center justify-between gap-2 text-z-sm font-emphasis">
      {{ captions[kind] }}
      <ZButton v-if="src" size="small" variant="text" :icon="zoom ? ZoomOut : ZoomIn" @click="zoom = !zoom">
        {{ zoom ? '还原' : '放大' }}
      </ZButton>
    </figcaption>
    <div v-if="src" class="cp-scrollbar max-h-132 overflow-auto rounded-z">
      <img
        :src="src" :alt="kind === 'solution' ? '9 块碎片的对应位置' : '按字母排列的 9 块壁画碎片'"
        class="block" :class="zoom ? 'max-w-none' : 'max-h-132 w-full object-contain'"
      >
    </div>
    <div v-else-if="error" role="alert">
      {{ error }}
      <ZButton variant="link" type="primary" @click="load">
        重试
      </ZButton>
    </div>
    <div v-else role="status">
      正在读取题图…
    </div>
  </figure>
</template>
