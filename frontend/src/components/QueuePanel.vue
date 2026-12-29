<script setup lang="ts">
import type { Action, Pending } from '../types'
import { ZButton, ZEmpty, ZIconButton } from '@codex-proxy/ui'
import { ChevronRight, History, Layers, LoaderCircle, Pause, Play, Square, X } from '@lucide/vue'
import { computed, onMounted, onUnmounted, ref, useTemplateRef, watch } from 'vue'
import { api } from '../api'
import { useQuery } from '../composables/useQuery'
import { useDesk } from '../desk'
import { duration, efforts, jobTime, questionLabel, statuses, topics } from '../display'
import ResultTag from './ResultTag.vue'

defineProps<{ jobId?: number }>()
const desk = useDesk()
const list = useTemplateRef('list')
const paused = computed(() => desk.queue?.paused ?? false)
const patrolActive = computed(() => desk.queue?.patrolActive)
const hasWork = computed(() => desk.pending.length > 0 || patrolActive.value)
const waiting = computed(() => desk.queue?.waiting ?? 0)
const confirm = ref<{ action: Action, label: string }>()
const queued = computed(() => desk.pending.filter(job => job.status === 'queued'))
const active = computed(() => desk.pending.length - queued.value.length)
const hasMultiple = computed(() => desk.pending[0]?.batch !== desk.pending.at(-1)?.batch)
const recent = useQuery(() => desk.canRead
  ? [desk.epoch, desk.versions?.history]
  : undefined, () => api.history({ pageSize: 4 }))
const latest = computed(() => recent.data.value?.items.slice(0, desk.pending.length > 2
  ? 3
  : 4) ?? [])
onUnmounted(() => desk.showProgress = false)
onMounted(() => {
  desk.showProgress = true
  list.value?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' })
})

function requestCancel(job: Pending) {
  const action: Action = { action: 'cancel', id: job.id }
  if (job.status === 'queued') {
    void desk.control(action)
    return
  }
  confirm.value = { action, label: `停止「${job.account.name}」的测试？已提交的请求可能产生用量` }
}

function progressText(job: Pending) {
  const p = desk.progress.find(item => item.id === job.id)
  const pieces = [
    job.startedAt
      ? duration(desk.now - job.startedAt)
      : '',
  ]
  if (p) {
    if (job.spec.question === 'fingerprint')
      pieces.unshift(`第 ${p.round}/3 轮`)
    pieces.push(p.chars
      ? `${p.chars} 字`
      : '等待回答')
  }
  return pieces.filter(Boolean).join(' · ')
}
function cancelBatch(batch: number) {
  confirm.value = {
    action: { action: 'cancelBatch', batch },
    label: `停止批次 #${batch} 中的所有测试？其他批次将保留`,
  }
}
function cancelAll() {
  if (!desk.queue)
    return
  confirm.value = {
    action: { action: 'cancelAll', revision: desk.revision },
    label: patrolActive.value
      ? '停止全部手动测试和当前巡检，包括还未入队的账号？后续定时计划将保留，已发出的请求可能产生用量'
      : `停止队列中的全部 ${desk.pending.length} 个账号？已发出的请求可能产生用量`,
  }
}
async function accept() {
  const state = confirm.value
  if (state && await desk.control(state.action))
    confirm.value = undefined
}
watch(() => desk.revision, () => {
  const action = confirm.value?.action
  if ((action?.action === 'cancel' && !desk.pending.some(j => j.id === action.id))
    || (action?.action === 'cancelBatch' && !desk.pending.some(j => j.batch === action.batch))
    || action?.action === 'cancelAll') {
    confirm.value = undefined
  }
})
</script>

<template>
  <section id="queue" class="flex min-w-0 flex-col gap-3" aria-labelledby="queue-title">
    <p v-if="desk.actionError || desk.syncError" class="text-z-sm wrap-anywhere text-z-error-text" role="alert">
      {{ desk.actionError || desk.syncError }}
    </p>
    <section>
      <header class="mb-2 flex min-h-8 flex-wrap items-center gap-x-1.5 gap-y-1">
        <h2 id="queue-title" class="section-title">
          测试队列
        </h2>
        <span v-if="desk.pending.length" class="count" role="status">{{ active }} 进行中 · {{ queued.length }} 排队</span>
        <div v-if="hasWork" class="ml-auto flex items-center gap-1">
          <ZButton
            size="small" variant="text" :icon="paused ? Play : Pause"
            :disabled="!!desk.busy" @click="desk.control({ action: paused ? 'resume' : 'pause' })"
          >
            {{ paused ? '继续' : '暂停' }}
          </ZButton>
          <ZButton
            v-if="desk.pending.length > 1 || patrolActive" size="small" type="danger" variant="text" :disabled="!!desk.busy"
            @click="cancelAll"
          >
            停止全部
          </ZButton>
        </div>
        <span v-else class="ml-auto inline-flex items-center gap-1.5 text-z-sm text-z-text-secondary">
          <Layers :size="15" aria-hidden="true" />并行数 {{ desk.concurrency }}
        </span>
      </header>
      <div v-if="!hasWork" class="flex flex-col gap-1 rounded-z-lg bg-z-fill-alter px-4 py-3.5 leading-relaxed">
        <strong>{{ desk.loading ? '正在同步队列…' : '暂无进行中的测试' }}</strong>
        <span class="text-z-sm text-z-text-secondary">最多同时测试 {{ desk.concurrency }} 个账号，关闭页面后仍会继续执行</span>
      </div>
      <template v-else>
        <div v-if="confirm" role="alert" class="mb-2 flex flex-wrap items-center gap-2 rounded-z bg-z-error-container p-2 text-z-sm text-z-error-on-container">
          <p class="basis-full wrap-anywhere">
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
          已暂停调度，正在测试的账号会继续完成当前题目
        </p>
        <p v-else-if="active > desk.concurrency" class="mb-2 rounded-z bg-z-fill-alter px-3 py-2 text-z-sm text-z-text-secondary">
          并行数已调至 {{ desk.concurrency }}，已启动的测试会继续完成
        </p>
        <div v-if="patrolActive" class="mb-2 flex flex-wrap items-center justify-between gap-1 rounded-z bg-z-fill-alter px-3 py-1.5 text-z-sm text-z-text-secondary">
          <span>自动巡检{{ waiting ? ` · 还有 ${waiting} 项等待入队` : '进行中' }}</span>
          <ZButton variant="link" size="small" type="primary" @click="desk.navigate('patrol')">
            查看巡检
          </ZButton>
        </div>
        <ol ref="list" class="cp-scrollbar space-y-1.5 overflow-y-auto">
          <li v-for="(job, index) in desk.pending" :key="job.id" :aria-current="job.id === jobId || undefined">
            <div v-if="hasMultiple && job.batch !== desk.pending[index - 1]?.batch" class="flex items-center justify-between px-1 text-z-sm text-z-text-secondary">
              <span>批次 #{{ job.batch }}</span>
              <ZButton size="small" variant="link" :aria-label="`停止批次 #${job.batch}`" :disabled="!!desk.busy" @click="cancelBatch(job.batch)">
                停止本批
              </ZButton>
            </div>
            <div
              class="flex items-center gap-2.5 rounded-z px-2.5 py-2"
              :class="job.status === 'queued' ? 'bg-z-fill-alter' : 'bg-z-primary-container text-z-primary-on-container'"
            >
              <span class="flex w-5 shrink-0 justify-center text-z-sm font-bold tabular-nums">
                <LoaderCircle v-if="job.status !== 'queued'" :size="17" class="animate-spin motion-reduce:animate-none" aria-hidden="true" />
                <template v-else>{{ index + 1 - active }}</template>
              </span>
              <div class="min-w-0 flex-1 leading-relaxed">
                <div class="flex items-center gap-2 font-bold">
                  <span class="truncate" :title="job.account.name">{{ job.account.name }}</span>
                  <span class="shrink-0 text-z-sm font-emphasis">{{ statuses[job.status] }}</span>
                </div>
                <div class="flex flex-wrap justify-between gap-x-2 text-z-sm text-z-text-secondary">
                  <span class="truncate">{{ job.patrolId ? '巡检 · ' : '' }}{{ questionLabel(job) }} · {{ job.spec.model }} · {{ efforts[job.spec.effort] }}</span>
                  <span v-if="job.status !== 'queued'" class="tabular-nums">{{ progressText(job) }}</span>
                </div>
              </div>
              <ZIconButton
                size="small" :aria-label="(job.status === 'queued' ? '移除 ' : '停止 ') + job.account.name"
                :disabled="job.status === 'cancelling' || !!desk.busy" @click="requestCancel(job)"
              >
                <X v-if="job.status === 'queued'" :size="15" />
                <Square v-else :size="14" />
              </ZIconButton>
            </div>
          </li>
        </ol>
        <p class="mt-2 text-z-xs leading-relaxed text-z-text-secondary">
          队列内的账号暂时不能重复测试，关闭页面后仍会继续执行
        </p>
      </template>
    </section>

    <section class="flex grow flex-col border-t border-z-border-secondary pt-2" aria-labelledby="recent-title">
      <header class="mb-1 flex min-h-9 items-center justify-between gap-2">
        <h2 id="recent-title" class="section-title">
          最近结果
        </h2>
        <ZButton variant="link" size="small" type="primary" @click="desk.navigate('history')">
          全部记录 <ChevronRight :size="14" aria-hidden="true" />
        </ZButton>
      </header>
      <p v-if="recent.error.value" role="alert" class="text-z-sm text-z-error-text">
        {{ recent.error.value }}
        <ZButton size="small" @click="recent.reload()">
          重试
        </ZButton>
      </p>
      <p v-else-if="recent.loading.value && !latest.length" role="status">
        正在读取最近结果…
      </p>
      <ZEmpty v-else-if="!latest.length" :icon="History" title="还没有测试记录" description="完成后可查看评分、用量与原始回答" surface="none" size="small" class="min-h-32 flex-1 content-center" />
      <div v-else class="flex flex-col">
        <button
          v-for="job in latest" :key="job.id" type="button"
          class="flex min-h-14 items-center gap-2 rounded-z px-1 py-1.5 text-left hover:bg-z-fill-alter"
          aria-haspopup="dialog" @click="desk.openReport(job.id, recent.data.value?.orderedIds ?? [])"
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
  </section>
</template>

<style scoped>
.section-title {
  font-size: 1.05rem;
}
header :deep(button) {
  padding-inline: 4px;
}
.count {
  padding-inline: 6px;
  font-size: var(--z-font-size-xs);
}
ol {
  max-height: 19rem;
}
li[aria-current='true'] > div:last-child {
  box-shadow: inset 0 0 0 1px var(--z-color-primary);
}
</style>
