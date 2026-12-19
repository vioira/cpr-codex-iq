<script setup lang="ts">
import { ZButton } from '@codex-proxy/ui'
import { Image, Play, RotateCcw } from '@lucide/vue'
import { computed, ref } from 'vue'
import { previewUrl } from '../svg'

const props = defineProps<{ text: string }>()
const still = ref(window.matchMedia('(prefers-reduced-motion: reduce)').matches)
const reload = ref(0)
const url = computed(() => previewUrl(props.text, still.value))
const failed = ref(false)
</script>

<template>
  <section>
    <header class="mb-3 flex flex-wrap items-center gap-2">
      <h3 class="mr-auto text-base font-bold">
        鹈鹕骑自行车
      </h3>
      <template v-if="url && !failed">
        <ZButton :icon="still ? Play : Image" size="small" @click="still = !still">
          {{ still ? '播放动画' : '查看静帧' }}
        </ZButton>
        <ZButton v-if="!still" :icon="RotateCcw" size="small" @click="reload++">
          重播
        </ZButton>
      </template>
    </header>
    <div v-if="url && !failed" class="rounded-z-lg bg-white">
      <img :key="reload" class="mx-auto block max-h-120 w-full object-contain" :src="url" alt="模型绘制的鹈鹕骑自行车 SVG" @error="failed = true">
    </div>
    <div v-else role="status" class="rounded-z bg-z-warning-container p-3 text-z-warning-on-container">
      SVG 格式不完整、过于复杂或包含不支持的内容，已停用预览。可在下方查看源码
    </div>
    <p class="mt-3 text-z-sm text-z-text-secondary">
      请检查鹈鹕的喙与喉囊、车架连接、脚与踏板位置，以及骑行动作是否连贯
    </p>
  </section>
</template>
