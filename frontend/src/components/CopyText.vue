<script setup lang="ts">
import { ZButton } from '@codex-proxy/ui'
import { Check, Copy } from '@lucide/vue'
import { nextTick, onUnmounted, ref, useTemplateRef, watch } from 'vue'

const props = defineProps<{ value: string, label: string }>()
const copied = ref(false)
const manual = ref(false)
const field = useTemplateRef<HTMLTextAreaElement>('field')
let timer: number | undefined
watch(() => props.value, () => {
  manual.value = false
  copied.value = false
})
async function copy() {
  try {
    await navigator.clipboard.writeText(props.value)
    copied.value = true
    window.clearTimeout(timer)
    timer = window.setTimeout(() => copied.value = false, 1800)
  }
  catch {
    manual.value = !manual.value
    await nextTick()
    field.value?.focus()
    field.value?.select()
  }
}
onUnmounted(() => window.clearTimeout(timer))
</script>

<template>
  <ZButton :icon="copied ? Check : Copy" size="small" :disabled="!value" @click="copy">
    {{ copied ? '已复制' : manual ? '收起文本' : label }}
  </ZButton>
  <div v-if="manual" class="basis-full rounded-z bg-z-fill-alter p-3">
    <p class="mb-2 text-z-sm" role="status">
      浏览器限制了自动复制，已选中文本，请按 Ctrl / ⌘ + C 或长按复制
    </p>
    <textarea ref="field" class="cp-scrollbar w-full resize-y rounded-z bg-z-bg-container p-2 font-mono text-z-sm" readonly rows="4" aria-label="手动复制文本" :value="value" />
  </div>
</template>
