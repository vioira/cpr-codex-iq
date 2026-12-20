<script setup lang="ts">
import type { Job } from '../types'
import { ZButton, ZDialog, ZIconButton, ZScrollbar } from '@codex-proxy/ui'
import { ChevronLeft, ChevronRight, RotateCcw } from '@lucide/vue'
import { computed, ref } from 'vue'
import { useDesk } from '../desk'
import { questionLabel, topics } from '../display'
import ReportDetails from './ReportDetails.vue'
import ResultTag from './ResultTag.vue'

const props = defineProps<{ jobs: Job[], initialIndex: number }>()
const desk = useDesk()
const index = ref(props.initialIndex)
const job = computed(() => props.jobs[index.value]!)
const locked = computed(() => desk.occupied.has(job.value.account.id))
</script>

<template>
  <ZDialog title="测试详情" width="54rem" :model-value="true" :draggable="false" :body-scrollable="false" @closed="desk.details = undefined">
    <template #header="{ titleId }">
      <div class="flex min-w-0 items-center gap-2.5" aria-live="polite">
        <span class="hidden size-8 shrink-0 items-center justify-center rounded-z sm:flex" :class="topics[job.spec.question].tone">
          <component :is="topics[job.spec.question].icon" :size="18" aria-hidden="true" />
        </span>
        <div class="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
          <h2 :id="titleId" class="line-clamp-2 text-base leading-snug font-heavy wrap-anywhere text-z-text sm:text-lg" :title="job.account.name">
            <span class="sr-only">测试详情 · </span>{{ job.account.name }} · {{ questionLabel(job) }}
          </h2>
          <ResultTag :job="job" />
        </div>
      </div>
    </template>
    <ZScrollbar :key="job.id" class="-mr-2 pr-2 sm:-mr-3 sm:pr-3">
      <ReportDetails :job="job" />
    </ZScrollbar>
    <template #footer>
      <div v-if="jobs.length > 1" class="mr-auto flex items-center gap-1 sm:gap-2">
        <ZIconButton aria-label="上一条结果" title="上一条结果" size="small" :disabled="index === 0" @click="index--">
          <ChevronLeft :size="17" />
        </ZIconButton>
        <span class="text-z-sm tabular-nums text-z-text-secondary">{{ index + 1 }} / {{ jobs.length }}</span>
        <ZIconButton aria-label="下一条结果" title="下一条结果" size="small" :disabled="index + 1 === jobs.length" @click="index++">
          <ChevronRight :size="17" />
        </ZIconButton>
      </div>
      <ZButton type="primary" :disabled="locked || !!desk.busy" @click="desk.configure(job)">
        <RotateCcw class="hidden min-[320px]:block" :size="15" aria-hidden="true" />
        {{ locked ? '已在队列' : '复用配置' }}
      </ZButton>
    </template>
  </ZDialog>
</template>
