<script setup lang="ts">
import type { Recent } from '../types'
import { Check, CircleAlert, Minus, X } from '@lucide/vue'
import { computed } from 'vue'
import { useDesk } from '../desk'
import { formatTime, jobTime, questionLabel, resultLabel, summaryTone, topics } from '../display'
import AccountResultButton from './AccountResultButton.vue'
import ResultTag from './ResultTag.vue'

const props = defineProps<{ name: string, matching: Recent[], ids: number[] }>()
const desk = useDesk()
const latest = computed(() => props.matching[0])
const recent = computed(() => props.matching.slice(0, 5))

function mark(job: Recent) {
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

function openReport(job: Recent) {
  desk.openReport(job.id, props.ids)
}
</script>

<template>
  <AccountResultButton
    v-if="latest" class="last-result min-w-0" :job="latest"
    :label="`查看 ${name} 的最近结果`" @select="openReport"
  >
    <span class="last-info flex w-full min-w-0 flex-col items-start gap-1">
      <ResultTag :job="latest" />
      <span class="timestamp block max-w-full truncate text-z-xs tabular-nums text-z-text-secondary">
        {{ formatTime(latest.finishedAt) }}<span class="elapsed"> · {{ jobTime(latest) }}</span>
      </span>
    </span>
  </AccountResultButton>
  <span v-else class="last-result text-z-sm text-z-text-secondary">暂无记录</span>
  <div class="recent flex min-w-0 items-center" role="group" :aria-label="`${name} 的本题近 5 次结果，包含所有配置，从新到旧`">
    <AccountResultButton
      v-for="(job, i) in recent" :key="job.id" class="mark rounded-z-sm hover:bg-z-fill-secondary"
      :job="job" :label="`${name} 第 ${i + 1} 条 · ${questionLabel(job)} · ${resultLabel(job)}`"
      @select="openReport"
    >
      <span class="symbol" :class="summaryTone(job)">
        <component :is="mark(job)" :size="12" :stroke-width="2.3" aria-hidden="true" />
      </span>
    </AccountResultButton>
    <span v-for="i in 5 - recent.length" :key="`blank-${i}`" class="mark" aria-hidden="true"><span class="h-0.5 w-2 rounded-full bg-z-border" /></span>
  </div>
</template>

<style scoped>
.last-result {
  justify-self: start;
  max-width: 100%;
}
.last-info:hover {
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
  }
  .last-info {
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }
  .recent {
    grid-area: 2 / 2;
  }
}
@container accounts (max-width: 395px) {
  .timestamp {
    display: none;
  }
}
</style>
