<script setup lang="ts">
import { ZButton, ZDialog, ZIconButton, ZScrollbar } from '@codex-proxy/ui'
import { ChevronLeft, ChevronRight, RotateCcw } from '@lucide/vue'
import { computed, ref } from 'vue'
import { useReports } from '../composables/useReports'
import { useDesk } from '../desk'
import { questionLabel, topics } from '../display'
import ReportDetails from './ReportDetails.vue'
import ResultTag from './ResultTag.vue'

const props = defineProps<{ ids: number[], initialIndex: number }>()
const desk = useDesk()
const index = ref(props.initialIndex)
const { data, error, reload, loading } = useReports(() => props.ids[index.value]!)
const job = computed(() => data.value?.job)
const locked = computed(() => !!job.value && desk.occupied.has(job.value.account.id))
</script>

<template>
  <ZDialog title="测试详情" width="54rem" :model-value="true" :draggable="false" :body-scrollable="false" @closed="desk.details = undefined">
    <template #header="{ titleId }">
      <div v-if="job" class="flex min-w-0 items-center gap-2.5" aria-live="polite">
        <span class="hidden size-8 shrink-0 items-center justify-center rounded-z sm:flex" :class="topics[job.spec.question].tone">
          <component :is="topics[job.spec.question].icon" :size="18" aria-hidden="true" />
        </span>
        <h2 :id="titleId" class="flex min-w-0 flex-1 flex-col gap-1 text-base leading-snug font-heavy text-z-text sm:flex-row sm:items-center sm:gap-1.5 sm:text-lg" :title="job.account.name || job.account.id">
          <span class="sr-only">测试详情 · </span>
          <span class="truncate">{{ job.account.name || job.account.id }}</span>
          <span class="flex min-w-0 items-center gap-2 sm:max-w-[65%] sm:shrink-0 sm:gap-3">
            <span class="shrink-0 max-sm:text-z-sm max-sm:font-emphasis max-sm:text-z-text-secondary">
              <span class="hidden sm:inline">· </span>{{ questionLabel(job) }}
            </span>
            <ResultTag :job="job" />
          </span>
        </h2>
      </div>
      <h2 v-else :id="titleId" class="section-title">
        测试详情
      </h2>
    </template>
    <!-- 预留固定阅读区，小屏由弹框的弹性布局压缩。换记录时只重置正文和滚动位置。 -->
    <ZScrollbar :key="ids[index]" height="40rem" class="-mr-2 pr-2 sm:-mr-3 sm:pr-3">
      <div v-if="error" role="alert" class="rounded-z bg-z-error-container p-3 text-z-error-on-container">
        {{ error }}
        <ZButton variant="link" type="primary" @click="reload()">
          重新读取
        </ZButton>
      </div>
      <ReportDetails v-else-if="data" :job="data.job" :report="data.report" @rescored="reload()" />
      <p v-else-if="loading" role="status">
        正在读取报告…
      </p>
    </ZScrollbar>
    <template #footer>
      <div v-if="ids.length > 1" class="mr-auto flex items-center gap-1 sm:gap-2">
        <ZIconButton aria-label="上一条结果" title="上一条结果" size="small" :disabled="index === 0" @click="index--">
          <ChevronLeft :size="17" />
        </ZIconButton>
        <span class="w-16 text-center text-z-sm whitespace-nowrap tabular-nums text-z-text-secondary">{{ index + 1 }} / {{ ids.length }}</span>
        <ZIconButton aria-label="下一条结果" title="下一条结果" size="small" :disabled="index + 1 === ids.length" @click="index++">
          <ChevronRight :size="17" />
        </ZIconButton>
      </div>
      <ZButton v-if="job" type="primary" :disabled="locked || !!desk.busy" @click="desk.configure(job)">
        <RotateCcw class="hidden min-[320px]:block" :size="15" aria-hidden="true" />
        {{ locked ? '已在队列' : '复用配置' }}
      </ZButton>
    </template>
  </ZDialog>
</template>
