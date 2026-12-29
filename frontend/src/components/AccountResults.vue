<script setup lang="ts">
import type { Job } from '../types'
import { Check, CircleAlert, Minus, X } from '@lucide/vue'
import { computed } from 'vue'
import { useDesk } from '../desk'
import { formatTime, jobTime, questionLabel, resultLabel, summaryTone, topics } from '../display'
import ResultTag from './ResultTag.vue'

const props = defineProps<{ name: string, matching: Job[] }>()
const desk = useDesk()
const latest = computed(() => props.matching[0])
const recent = computed(() => props.matching.slice(0, 5))

function mark(job: Job) {
  if (job.status === 'failed')
    return CircleAlert
  switch (summaryTone(job)) {
    case 'success': return Check
    case 'danger': return X
    case 'warning': return CircleAlert
    case 'default': return Minus
    default: return topics[job.spec.question].icon
  }
}

function description(job: Job) {
  return `${questionLabel(job)} · ${resultLabel(job)} · ${formatTime(job.finishedAt, true)} · ${jobTime(job)}`
}
</script>

<template>
  <button
    v-if="latest" type="button" class="last-result flex min-w-0 flex-col items-start gap-1 rounded-z-sm text-left"
    :title="description(latest)" :aria-label="`查看 ${name} 的最近结果`" aria-haspopup="dialog"
    @click="desk.openReport(latest, matching)"
  >
    <ResultTag :job="latest" />
    <span class="block max-w-full truncate text-z-xs tabular-nums text-z-text-secondary">
      {{ formatTime(latest.finishedAt) }}<span class="elapsed"> · {{ jobTime(latest) }}</span>
    </span>
  </button>
  <span v-else class="last-result text-z-sm text-z-text-secondary">暂无记录</span>
  <div class="recent flex min-w-0 items-center" role="group" :aria-label="`${name} 的同配置近 5 次结果，从新到旧`">
    <button
      v-for="(job, i) in recent" :key="job.id" type="button" class="mark rounded-z-sm hover:bg-z-fill-secondary"
      :aria-label="`${name} 第 ${i + 1} 条 · ${description(job)}`" :title="description(job)" aria-haspopup="dialog"
      @click="desk.openReport(job, matching)"
    >
      <span class="symbol" :class="summaryTone(job)">
        <component :is="mark(job)" :size="12" :stroke-width="2.3" aria-hidden="true" />
      </span>
    </button>
    <span v-for="i in 5 - recent.length" :key="`blank-${i}`" class="mark" aria-hidden="true"><span class="h-0.5 w-2 rounded-full bg-z-border" /></span>
  </div>
</template>

<style scoped>
.last-result {
  justify-self: start;
  max-width: 100%;
}
button.last-result:hover {
  text-decoration: underline;
  text-underline-offset: 2px;
}
.mark {
  display: grid;
  place-items: center;
  width: min(20%, 30px);
  min-height: 34px;
}
.symbol {
  width: 18px;
  height: 18px;
  border-radius: 50%;
  display: grid;
  place-items: center;
}
.success {
  color: var(--z-color-success-on-container);
  background: var(--z-color-success-container);
}
.danger {
  color: var(--z-color-error-on-container);
  background: var(--z-color-error-container);
}
.warning {
  color: var(--z-color-warning-on-container);
  background: var(--z-color-warning-container);
}
.primary {
  color: var(--z-color-primary-on-container);
  background: var(--z-color-primary-container);
}
.default {
  color: var(--z-color-text-secondary);
  background: var(--z-color-fill-tertiary);
}
@container accounts (max-width: 720px) {
  .elapsed {
    display: none;
  }
}
@container accounts (max-width: 595px) {
  .last-result {
    grid-area: 2 / 1;
    width: 100%;
    padding-left: 24px;
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }
  .recent {
    grid-area: 2 / 2;
  }
}
@container accounts (max-width: 395px) {
  .last-result > span:last-child:not(:first-child) {
    display: none;
  }
}
</style>
