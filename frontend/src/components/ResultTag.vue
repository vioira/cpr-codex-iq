<script setup lang="ts">
import type { Job } from '../types'
import { ZTag } from '@codex-proxy/ui'
import { resultLabel, summaryTone } from '../display'

defineProps<{ job: Job }>()
</script>

<template>
  <ZTag size="small" :type="summaryTone(job)" class="max-w-full">
    <span class="block truncate">{{ resultLabel(job) }}</span>
  </ZTag>
</template>
