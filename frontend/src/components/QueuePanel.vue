<script setup lang="ts">
import type { Action, Job } from '../types'
import { ZButton, ZCard, ZEmpty, ZIconButton } from '@codex-proxy/ui'
import { ChevronRight, History, ListOrdered, LoaderCircle, Pause, Play, Square, X } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useDesk } from '../desk'
import { duration, efforts, jobTime, questionLabel, statuses, topics } from '../display'
import ResultTag from './ResultTag.vue'

const desk = useDesk()
const paused = computed(() => desk.snapshot?.paused ?? false)
const progress = computed(() => desk.snapshot?.progress)
const confirm = ref<{ action: Action, label: string }>()
const batch = computed(() => desk.pending[0]?.batch)
const hasMultiple = computed(() => desk.pending.some(j => j.batch !== batch.value))
const latest = computed(() => desk.history.slice(0, desk.pending.length > 2
  ? 3
  : 4))
const waitingForImage = computed(() => !desk.snapshot?.rp040Ready && desk.pending[0]?.spec.rp040)
function requestCancel(job: Job) {
  const action: Action = { action: 'cancel', id: job.id }
  if (job.status === 'queued') {
    void desk.control(action)
    return
  }
  confirm.value = { action, label: `停止「${job.account.name}」的测试？已提交的请求可能产生用量` }
}

function progressText(job: Job) {
  const p = progress.value
  const pieces = [
    job.startedAt
      ? duration(desk.now - job.startedAt)
      : '',
  ]
  if (p && p.id === job.id) {
    if (job.spec.question === 'fingerprint')
      pieces.unshift(`第 ${p.round}/3 轮`)
    pieces.push(p.chars
      ? `${p.chars} 字`
      : '等待回答')
  }
  return pieces.filter(Boolean).join(' · ')
}
function cancelBatch() {
  if (batch.value !== undefined) {
    confirm.value = {
      action: { action: 'cancelBatch', batch: batch.value },
      label: '停止当前批次？后续批次将保留',
    }
  }
}
function cancelAll() {
  if (!desk.snapshot)
    return
  confirm.value = {
    action: { action: 'cancelAll', revision: desk.snapshot.revision },
    label: `停止队列中的全部 ${desk.pending.length} 个账号？已发出的请求可能产生用量`,
  }
}
async function accept() {
  const state = confirm.value
  if (state && await desk.control(state.action))
    confirm.value = undefined
}
watch(() => desk.pending.map(j => j.id).join(','), () => {
  confirm.value = undefined
})
</script>

<template>
  <ZCard id="queue" padding="compact" class="flex min-w-0 flex-col gap-4" aria-labelledby="queue-title">
    <section>
      <header class="mb-3 flex min-h-9 flex-wrap items-center gap-x-2 gap-y-1">
        <h2 id="queue-title" class="section-title">
          测试队列
        </h2>
        <span v-if="desk.pending.length" class="count">{{ desk.pending.length }}</span>
        <span class="sr-only" role="status">共 {{ desk.pending.length }} 个任务，{{ paused ? '已暂停' : '逐个执行' }}</span>
        <div v-if="desk.pending.length" class="ml-auto flex items-center gap-1">
          <ZButton
            size="small" variant="text" :icon="paused ? Play : Pause"
            :disabled="!!desk.busy" @click="desk.control({ action: paused ? 'resume' : 'pause' })"
          >
            {{ paused ? '继续' : '暂停' }}
          </ZButton>
          <ZButton
            v-if="desk.pending.length > 1" size="small" type="danger" variant="text" :disabled="!!desk.busy"
            @click="cancelAll"
          >
            停止全部
          </ZButton>
        </div>
        <span v-else class="ml-auto inline-flex items-center gap-1.5 text-z-sm text-z-text-secondary">
          <ListOrdered :size="15" aria-hidden="true" />串行执行
        </span>
      </header>
      <div v-if="!desk.pending.length" class="flex flex-col gap-1 rounded-z-lg bg-z-fill-alter px-4 py-3.5 leading-relaxed">
        <strong>{{ desk.loading ? '正在同步队列…' : '暂无进行中的测试' }}</strong>
        <span class="text-z-sm text-z-text-secondary">每次只测试一个账号，关闭页面后仍会继续执行</span>
      </div>
      <template v-else>
        <div v-if="confirm" role="alert" class="mb-2 flex flex-wrap items-center gap-2 rounded-z bg-z-error-container p-2 text-z-sm text-z-error-on-container">
          <p class="basis-full">
            {{ confirm.label }}
          </p>
          <ZButton size="small" :disabled="!!desk.busy" @click="confirm = undefined">
            返回
          </ZButton>
          <ZButton size="small" type="danger" :loading="desk.busy === 'control'" @click="accept">
            确认停止
          </ZButton>
        </div>
        <p v-if="paused" class="mb-2 rounded-z bg-z-warning-container px-3 py-2 text-z-sm text-z-warning-on-container">
          {{ waitingForImage ? '请选择庞贝题并重新导入 RP040 题图，再继续队列' : '已暂停调度，正在测试的账号会继续完成当前题目' }}
        </p>
        <ol class="cp-scrollbar max-h-50 space-y-1 overflow-y-auto overscroll-contain">
          <li
            v-for="(job, index) in desk.pending" :key="job.id" class="flex items-center gap-2.5 rounded-z px-2.5 py-2.5"
            :class="job.status === 'queued' ? 'bg-z-fill-alter' : 'bg-z-primary-container text-z-primary-on-container'"
          >
            <span class="flex w-5 shrink-0 justify-center text-z-sm font-bold tabular-nums">
              <LoaderCircle v-if="job.status !== 'queued'" :size="17" class="animate-spin motion-reduce:animate-none" aria-hidden="true" />
              <template v-else>{{ index + 1 }}</template>
            </span>
            <div class="min-w-0 flex-1 leading-relaxed">
              <div class="flex items-center gap-2 font-bold">
                <span class="truncate">{{ job.account.name }}</span>
                <span class="shrink-0 text-z-sm font-emphasis">{{ statuses[job.status] }}</span>
              </div>
              <p class="truncate text-z-sm text-z-text-secondary">
                {{ questionLabel(job) }} · {{ job.spec.model }} · {{ efforts[job.spec.effort] }}
              </p>
              <p v-if="job.status !== 'queued'" class="text-z-sm tabular-nums">
                {{ progressText(job) }}
              </p>
            </div>
            <ZIconButton
              size="small" :aria-label="(job.status === 'queued' ? '移除 ' : '停止 ') + job.account.name"
              :disabled="job.status === 'cancelling' || !!desk.busy" @click="requestCancel(job)"
            >
              <X v-if="job.status === 'queued'" :size="15" />
              <Square v-else :size="14" />
            </ZIconButton>
          </li>
        </ol>
        <div class="mt-2 flex flex-wrap items-center justify-between gap-1 text-z-sm text-z-text-secondary">
          <span>队列内的账号暂时不能重复测试</span>
          <ZButton v-if="hasMultiple" size="small" variant="link" :disabled="!!desk.busy" @click="cancelBatch">
            停止当前批次
          </ZButton>
        </div>
      </template>
    </section>

    <section class="flex min-h-0 flex-1 flex-col" aria-labelledby="recent-title">
      <header class="mb-1 flex min-h-9 items-center justify-between gap-2">
        <h2 id="recent-title" class="section-title">
          最近结果
        </h2>
        <ZButton variant="link" size="small" type="primary" @click="desk.navigate('history')">
          全部记录 <ChevronRight :size="14" aria-hidden="true" />
        </ZButton>
      </header>
      <ZEmpty v-if="!latest.length" :icon="History" title="还没有测试记录" description="完成后可查看评分、用量与原始回答" surface="none" size="small" class="min-h-32 flex-1 content-center" />
      <div v-else class="flex flex-col">
        <button
          v-for="job in latest" :key="job.id" type="button"
          class="flex min-h-15 items-center gap-2.5 rounded-z px-1.5 py-2 text-left hover:bg-z-fill-alter"
          @click="desk.navigate('report', job)"
        >
          <span class="flex size-8 shrink-0 items-center justify-center rounded-z" :class="topics[job.spec.question].tone">
            <component :is="topics[job.spec.question].icon" :size="17" aria-hidden="true" />
          </span>
          <span class="min-w-0 flex-1 leading-relaxed">
            <strong class="block truncate">{{ job.account.name }}</strong>
            <span class="block truncate text-z-sm text-z-text-secondary">{{ questionLabel(job) }} · {{ job.spec.model }} · {{ jobTime(job) }}</span>
          </span>
          <span class="min-w-0 max-w-[39%]">
            <ResultTag :job="job" />
          </span>
          <ChevronRight :size="15" class="shrink-0 text-z-text-tertiary" aria-hidden="true" />
        </button>
      </div>
    </section>
  </ZCard>
</template>
