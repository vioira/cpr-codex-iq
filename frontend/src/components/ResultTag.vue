<script setup lang="ts">
import type { Job } from '../types'
import { ZTag } from '@codex-proxy/ui'
import { ref, watch } from 'vue'
import { resultLabel, summaryTone } from '../display'
import { analyze } from '../fingerprint'

const props = defineProps<{ job: Job }>()
const prediction = ref('')
watch(() => props.job.id, async (id) => {
  prediction.value = ''
  if (props.job.spec.question !== 'fingerprint' || props.job.status !== 'completed' || props.job.slot === null)
    return
  prediction.value = '分析中…'
  try {
    const analysis = await analyze(id)
    if (props.job.id === id)
      prediction.value = analysis.label
  }
  catch {
    if (props.job.id === id)
      prediction.value = '查看采样'
  }
}, { immediate: true })
</script>

<template>
  <ZTag size="small" :type="summaryTone(job)" class="max-w-full">
    <span class="block truncate">{{ prediction || resultLabel(job) }}</span>
  </ZTag>
</template>
