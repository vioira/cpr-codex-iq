<script setup lang="ts">
import type { AccountSummary } from '../api/accounts'
import type { Choice } from '../types'
import { ZAvatar, ZButton, ZCheckbox, ZIconButton } from '@codex-proxy/ui'
import { ChevronDown, CircleAlert, Clock3, LoaderCircle, Play, Plus } from '@lucide/vue'
import { computed, ref, useId } from 'vue'
import { api } from '../api'
import { useQuery } from '../composables/useQuery'
import { useDesk } from '../desk'
import { accountSubtitle, efforts, formatTime, jobTime, questionLabel, statuses, topics } from '../display'
import { states, tone } from '../patrol'
import { accountRestriction } from '../selection'
import AccountResults from './AccountResults.vue'
import ResultTag from './ResultTag.vue'

const props = defineProps<{
  account: Choice
  order?: number
  records?: AccountSummary
  disabled: boolean
  starting: boolean
  expanded: boolean
}>()
const emit = defineEmits<{ toggle: [checked: boolean, range: boolean], start: [], expand: [], showQueue: [jobId: number] }>()
const desk = useDesk()
const detailsId = useId()
const showAll = ref(false)
const active = computed(() => desk.occupied.get(props.account.id))
const inspection = computed(() => props.records?.patrol)
const name = computed(() => props.account.name || props.account.id)
const secondary = computed(() => accountSubtitle(props.account))
const restriction = computed(() => accountRestriction(props.account))
const description = computed(() => {
  if (active.value)
    return `${questionLabel(active.value)} · ${statuses[active.value.status]}`
  if (restriction.value)
    return restriction.value.hint
  return props.order
    ? `启动顺序第 ${props.order} 位`
    : '可选'
})
const accents = ['blue', 'green', 'amber', 'red']
const accent = computed(() => {
  const n = Array.from(props.account.id).reduce((sum, c) => sum + c.charCodeAt(0), 0)
  return accents[n % accents.length]
})
const expandedResults = useQuery(() => props.expanded && desk.canRead && desk.page === 'home'
  ? [desk.epoch, desk.versions?.history, props.account.id]
  : undefined, () => api.summary({ accountId: props.account.id }))
const history = computed(() => expandedResults.data.value?.items ?? [])
const recent = computed(() => showAll.value
  ? history.value
  : history.value.slice(0, 3))
// checkbox 的 change 事件不包含 Shift 状态，取同次点击的修饰键。
let extend = false
function rememberShift(event: MouseEvent) {
  extend = event.shiftKey
}
</script>

<template>
  <div class="account-entry">
    <div class="account-line grid items-center" :class="{ chosen: order }">
      <div class="identity-column">
        <ZCheckbox
          class="account-row" :model-value="!!order" :aria-label="name" :disabled="disabled"
          :aria-description="description"
          @click="rememberShift" @update:model-value="emit('toggle', $event, extend)"
        >
          <template #label>
            <span class="identity flex min-w-0 items-center gap-2.5">
              <ZAvatar :size="32" shape="square" class="avatar" :class="accent" aria-hidden="true">
                {{ name.slice(0, 1).toUpperCase() }}
              </ZAvatar>
              <span class="min-w-0 leading-snug">
                <span class="block truncate font-bold" :title="name">{{ name }}</span>
                <span class="mt-0.5 flex min-w-0 items-center gap-2 text-z-xs font-medium text-z-text-secondary">
                  <span v-if="active" class="state" :class="active.status === 'queued' ? 'text-z-warning-text' : 'text-z-primary-text'" :title="questionLabel(active)">
                    <Clock3 v-if="active.status === 'queued'" :size="12" aria-hidden="true" />
                    <LoaderCircle v-else class="animate-spin motion-reduce:animate-none" :size="12" aria-hidden="true" />
                    {{ statuses[active.status] }}
                  </span>
                  <span v-else-if="restriction" class="state" :title="restriction.hint">
                    <CircleAlert :size="12" aria-hidden="true" />{{ restriction.label }}
                  </span>
                  <span v-else class="state text-z-success-text"><span class="size-1.5 rounded-full bg-z-success" />可选</span>
                  <span class="truncate" :title="secondary">{{ active ? questionLabel(active) : secondary }}</span>
                </span>
              </span>
            </span>
          </template>
        </ZCheckbox>
        <button
          v-if="inspection" type="button" class="patrol-badge rounded-z-sm px-1.5 text-z-xs font-emphasis" :class="tone(inspection.health ?? 'pending')"
          :title="`${inspection.planName} · 查看巡检历史`" :aria-label="`查看 ${name} 的巡检历史`"
          @click="desk.navigate('patrol', account.id)"
        >
          巡检 · {{ states[inspection.health ?? 'pending'] }}
        </button>
      </div>
      <AccountResults :name="name" :matching="records?.recent ?? []" :ids="records?.orderedIds ?? []" />
      <div class="actions flex items-center justify-between gap-1">
        <button
          v-if="active" type="button" class="min-h-8 flex-1 rounded-z text-z-sm font-emphasis text-z-primary-text hover:bg-z-primary-container"
          :aria-label="`查看 ${name} 的进度`" :title="description" aria-haspopup="dialog" @click="emit('showQueue', active.id)"
        >
          看进度
        </button>
        <button
          v-else-if="restriction" type="button" class="min-h-8 flex-1 rounded-z text-z-sm text-z-text-secondary hover:bg-z-fill-secondary"
          :aria-expanded="expanded" :aria-controls="detailsId" @click="emit('expand')"
        >
          受限原因
        </button>
        <button
          v-else-if="desk.selection.length" type="button"
          class="flex min-h-8 flex-1 items-center justify-center gap-1 rounded-z text-z-sm font-emphasis text-z-primary-text enabled:hover:bg-z-primary-container disabled:text-z-text-disabled"
          :aria-label="`${order ? '取消选择' : '加入选择'} ${name}`" :disabled="disabled" @click="emit('toggle', !order, $event.shiftKey)"
        >
          <template v-if="order">
            <span class="sequence">{{ order }}</span>取消
          </template>
          <template v-else>
            <Plus :size="14" aria-hidden="true" /> 加入
          </template>
        </button>
        <ZButton
          v-else class="run" size="small" type="primary" variant="plain" :icon="Play"
          :loading="starting" :disabled="disabled || !desk.canStartSingle" :aria-label="`测试 ${name}`"
          :title="`${questionLabel(desk)} · 预计 ${topics[desk.question].calls} 次请求，计入密钥用量`"
          @click="emit('start')"
        >
          测试
        </ZButton>
        <ZIconButton
          size="small" :aria-label="`${expanded ? '收起' : '展开'} ${name} 的近期记录`"
          :aria-expanded="expanded" :aria-controls="detailsId" @click="emit('expand')"
        >
          <ChevronDown :size="15" :class="{ 'rotate-180': expanded }" />
        </ZIconButton>
      </div>
    </div>
    <section v-if="expanded" :id="detailsId" class="mb-2 grid min-w-0 gap-1 rounded-z-lg bg-z-fill-alter p-2.5" :aria-label="`${name} 的近期记录`">
      <p v-if="restriction" class="mb-1 rounded-z bg-z-warning-container px-3 py-2 text-z-sm text-z-warning-on-container">
        {{ restriction.hint }}
      </p>
      <div class="flex items-center justify-between gap-1 px-1 text-z-sm text-z-text-secondary">
        <strong>近期记录 · 所有题目</strong>
        <ZButton v-if="history.length > 3" variant="link" type="primary" size="small" @click="showAll = !showAll">
          {{ showAll ? '收起' : `显示全部 ${history.length} 条` }}
        </ZButton>
      </div>
      <p v-if="expandedResults.error.value" class="text-z-sm text-z-error-text" role="alert">
        {{ expandedResults.error.value }}
        <ZButton size="small" @click="expandedResults.reload()">
          重试
        </ZButton>
      </p>
      <p v-else-if="expandedResults.loading.value && !history.length" role="status">
        正在读取…
      </p>
      <p v-else-if="!history.length" class="p-1 text-z-sm text-z-text-secondary">
        还没有测试记录
      </p>
      <button
        v-for="job in recent" :key="job.id" type="button" aria-haspopup="dialog"
        class="flex min-w-0 items-center gap-2 rounded-z p-1.5 text-left hover:bg-z-fill-secondary"
        @click="desk.openReport(job.id, expandedResults.data.value?.orderedIds ?? [])"
      >
        <span class="grid size-7 shrink-0 place-items-center rounded-z" :class="topics[job.spec.question].tone">
          <component :is="topics[job.spec.question].icon" :size="15" aria-hidden="true" />
        </span>
        <span class="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-0.5">
          <strong class="text-z-sm">{{ questionLabel(job) }}</strong>
          <span class="truncate text-z-xs text-z-text-secondary">{{ job.spec.model }} · {{ efforts[job.spec.effort] }}</span>
          <span class="text-z-xs tabular-nums text-z-text-secondary">{{ formatTime(job.finishedAt) }} · {{ jobTime(job) }}</span>
        </span>
        <span class="max-w-[38%]"><ResultTag :job="job" /></span>
      </button>
    </section>
  </div>
</template>

<style scoped>
.account-entry + .account-entry {
  border-top: 1px solid var(--z-color-border-secondary);
}
.account-line {
  grid-template-columns: var(--columns);
  column-gap: var(--column-gap);
  padding-inline: var(--inset);
  min-height: var(--row-height, 64px);
}
.identity-column {
  display: grid;
  align-content: center;
  min-width: 0;
  align-self: stretch;
}
.identity-column:has(.patrol-badge) {
  gap: 3px;
  padding-block: 5px;
}
.patrol-badge {
  justify-self: start;
  margin-left: 22px;
  line-height: 1.45;
}
.account-row {
  align-self: stretch;
  min-width: 0;
}
.account-line:not(.chosen):has(input:enabled):hover {
  background: var(--z-color-fill-alter);
}
.account-line.chosen {
  background: color-mix(in srgb, var(--z-color-primary-container) 68%, transparent);
}
.account-row:has(input:disabled) {
  opacity: 1;
}
.account-row:has(input:disabled) .identity {
  opacity: 0.75;
}
.state {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.sequence {
  min-width: 21px;
  padding-inline: 4px;
  line-height: 21px;
  background: var(--z-color-primary-container);
  border-radius: 99px;
  font-size: var(--z-font-size-xs);
  font-weight: 700;
}
.run {
  flex: 1;
  padding-inline: 6px;
}
.green {
  background: var(--z-color-success-container);
  color: var(--z-color-success-on-container);
}
.amber {
  background: var(--z-color-warning-container);
  color: var(--z-color-warning-on-container);
}
.red {
  background: var(--z-color-error-container);
  color: var(--z-color-error-on-container);
}
@container accounts (max-width: 595px) {
  .account-line {
    padding-block: 6px;
    grid-template-rows: minmax(40px, auto) auto;
  }
  .actions {
    grid-area: 1 / 2;
  }
}
@container accounts (max-width: 410px) {
  .avatar {
    display: none;
  }
  .identity {
    font-size: var(--z-font-size-sm);
  }
  .identity > span:last-child > span:last-child {
    gap: 4px;
  }
}
</style>
