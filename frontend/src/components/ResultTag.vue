<script setup lang="ts">
import type { Recent } from '../types'
import { ZTag } from '@codex-proxy/ui'
import { resultLabel, summaryTone } from '../display'

defineProps<{ job: Recent }>()
</script>

<template>
  <ZTag size="small" :type="summaryTone(job)" class="max-w-full">
    <span class="block truncate">{{ resultLabel(job) }}</span>
  </ZTag>
</template>
