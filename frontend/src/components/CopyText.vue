<script setup lang="ts">
import { ZButton } from '@codex-proxy/ui'
import { Check, Copy } from '@lucide/vue'
import { nextTick, onUnmounted, ref, useTemplateRef, watch } from 'vue'

const props = defineProps<{ value: string | (() => Promise<string>), label: string }>()
const copied = ref(false)
const manual = ref(false)
const preparing = ref(false)
const prepared = ref('')
const error = ref(false)
const field = useTemplateRef<HTMLTextAreaElement>('field')
let timer: number | undefined
let alive = true
watch(() => props.value, () => {
  manual.value = false
  copied.value = false
  error.value = false
  prepared.value = ''
})
async function copy() {
  if (manual.value) {
    manual.value = false
    return
  }
  if (preparing.value)
    return
  const value = props.value
  error.value = false
  if (typeof value === 'function') {
    preparing.value = true
    try {
      prepared.value = await value()
    }
    catch {
      error.value = true
      return
    }
    finally {
      preparing.value = false
    }
  }
  else {
    prepared.value = value
  }
  if (!alive || value !== props.value)
    return
  try {
    await navigator.clipboard.writeText(prepared.value)
    copied.value = true
    window.clearTimeout(timer)
    timer = window.setTimeout(() => copied.value = false, 1800)
  }
  catch {
    manual.value = true
    await nextTick()
    field.value?.focus()
    field.value?.select()
  }
}
onUnmounted(() => {
  alive = false
  window.clearTimeout(timer)
})
</script>

<template>
  <ZButton :icon="copied ? Check : Copy" size="small" :disabled="!value" :loading="preparing" @click="copy">
    {{ copied ? '已复制' : manual ? '收起文本' : label }}
  </ZButton>
  <span v-if="error" class="text-z-sm text-z-error-text" role="alert">准备文本失败，请重试</span>
  <div v-if="manual" class="basis-full rounded-z bg-z-fill-alter p-3">
    <p class="mb-2 text-z-sm" role="status">
      浏览器限制了自动复制，已选中文本，请按 Ctrl / ⌘ + C 或长按复制
    </p>
    <textarea ref="field" class="cp-scrollbar w-full resize-y rounded-z bg-z-bg-container p-2 font-mono text-z-sm" readonly rows="4" aria-label="手动复制文本" :value="prepared" />
  </div>
</template>
