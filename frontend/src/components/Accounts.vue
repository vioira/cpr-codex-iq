<script setup lang="ts">
import type { AccountFilter } from '../selection'
import { ZButton, ZCard, ZCheckbox, ZEmpty, ZIconButton, ZInput, ZPopover } from '@codex-proxy/ui'
import { ChevronRight, ChevronUp, CircleHelp, History, Layers, ListPlus, LoaderCircle, Play, Radar, RefreshCw, Search, Users } from '@lucide/vue'
import { computed, nextTick, ref, toRef, useTemplateRef, watch } from 'vue'
import { useAccounts } from '../composables/useAccounts'
import { useDesk } from '../desk'
import { questionLabel, topics } from '../display'
import { accountGroups, permitted, selectionRange, toggleSelection } from '../selection'
import AccountRow from './AccountRow.vue'
import BatchConfirm from './BatchConfirm.vue'
import BatchPlan from './BatchPlan.vue'

const props = defineProps<{ compact: boolean }>()
const emit = defineEmits<{ showQueue: [jobId?: number] }>()
const desk = useDesk()
const search = toRef(desk, 'accountSearch')
const filter = toRef(desk, 'accountFilter')
const filters = {
  all: '全部',
  available: '可选',
  occupied: '占用',
  selected: '已选',
} satisfies Record<AccountFilter, string>
const confirm = ref(false)
const pageSize = 50
const page = ref(1)
const list = useTemplateRef('list')
const hasAccounts = computed(() => !desk.catalogBusy && desk.accounts.length > 0)
const count = computed(() => desk.selection.length)
const selected = computed(() => new Map(desk.selection.map((id, i) => [id, i + 1])))
const multiple = computed(() => count.value > 1)
const queued = computed(() => desk.pending.filter(j => j.status === 'queued').length)
const resultHint = computed(() => `同一账号的「${topics[desk.question].name}」记录按完成时间从新到旧排列，不限模型、推理强度、题图和密钥。`)
const runningId = ref<string>()
const expanded = ref<string>()
const groups = computed(() => accountGroups(desk.accounts, search.value, desk.occupied, selected.value))
const visible = computed(() => groups.value[filter.value])
const available = computed(() => visible.value.filter(a => permitted(a, desk.occupied)).map(a => a.id))
const rows = computed(() => visible.value.slice((page.value - 1) * pageSize, page.value * pageSize))
const { records, summaryError, reloadSummaries } = useAccounts(rows)
const pages = computed(() => Math.ceil(visible.value.length / pageSize))
const remaining = computed(() => Math.max(0, desk.capacity - count.value))
const checked = computed(() => available.value.filter(id => selected.value.has(id)).length)
const partial = computed(() => desk.catalogMore && filter.value !== 'selected')
const allChecked = computed(() => !partial.value && checked.value > 0 && checked.value === available.value.length)
const atLimit = computed(() => !remaining.value && checked.value > 0 && !allChecked.value)
const bulkLabel = computed(() => atLimit.value || allChecked.value
  ? `取消勾选 (${checked.value})`
  : partial.value
    ? `全选可用 (最多 ${checked.value + remaining.value})`
    : `${search.value ? '全选匹配' : '全选可用'} (${Math.min(available.value.length, checked.value + remaining.value)})`)
const submitting = computed(() => desk.busy === 'submit')
let anchor: string | undefined

// 默认列表只在翻过已加载的末页时续读。全文搜索和跨目录筛选需要完整范围。
const needsAll = computed(() => partial.value && (!!search.value.trim() || filter.value !== 'all'))
watch([
  () => desk.canRead && desk.page === 'home',
  needsAll,
  search,
  filter,
  () => desk.pagingBusy || !!desk.pagingError,
], ([active, needed, , , busy], _, cleanup) => {
  if (!active || !needed || busy)
    return
  const timer = window.setTimeout(() => void desk.moreAccounts(true), 160)
  cleanup(() => window.clearTimeout(timer))
})

watch([
  search,
  filter,
  () => desk.clientKeyId,
  () => desk.model,
], () => {
  page.value = 1
  anchor = undefined
  expanded.value = undefined
  list.value?.scrollTo({ top: 0 })
})
watch(pages, n => page.value = Math.max(1, Math.min(page.value, n)))
watch(page, () => {
  expanded.value = undefined
  list.value?.scrollTo({ top: 0 })
})
watch([
  () => desk.spec,
  () => desk.concurrency,
  () => desk.selection,
], () => {
  confirm.value = false
  if (!count.value) {
    anchor = undefined
    if (filter.value === 'selected')
      filter.value = 'all'
  }
})

function toggle(ids: string[], value: boolean) {
  desk.selection = toggleSelection(desk.selection, ids, value, desk.capacity)
  desk.actionError = ''
  anchor = undefined
}

async function toggleAll(value: boolean) {
  if (!value || atLimit.value) {
    toggle(available.value, false)
    return
  }
  if (partial.value && available.value.length - checked.value < remaining.value) {
    const query = search.value
    const mode = filter.value
    if (!await desk.moreAccounts(true) || query !== search.value || mode !== filter.value || submitting.value)
      return
  }
  toggle(available.value, true)
}

function toggleRow(id: string, value: boolean, range: boolean) {
  toggle(range
    ? selectionRange(available.value, anchor, id)
    : [id], value)
  anchor = id
}

function resetFilters() {
  filter.value = 'all'
  search.value = ''
}

async function changePage(next: number) {
  if (next > pages.value && partial.value && !await desk.moreAccounts())
    return
  page.value = Math.max(1, Math.min(next, pages.value))
  await nextTick()
  // 窄屏上整页滚动，翻页后从新的一页首行开始，保留 Shift 连选的起点。
  list.value?.scrollIntoView({ block: 'start' })
  list.value?.focus({ preventScroll: true })
}

async function submit(singleId?: string) {
  if (multiple.value && !confirm.value) {
    confirm.value = desk.canStart
    return
  }
  runningId.value = singleId
  const submitted = await desk.start(singleId)
  runningId.value = undefined
  if (submitted) {
    if (singleId === undefined)
      resetFilters()
    if (props.compact && desk.page === 'home')
      emit('showQueue')
  }
}
</script>

<template>
  <div class="work-grid" :class="{ 'has-side': multiple }">
    <ZCard class="account-panel flex min-h-0 min-w-0 flex-col" padding="compact" aria-labelledby="account-title">
      <header class="flex items-center gap-2">
        <span v-if="compact" class="account-icon inline-flex size-7 shrink-0 items-center justify-center rounded-z bg-z-primary-container text-z-primary-on-container">
          <Users :size="16" aria-hidden="true" />
        </span>
        <h2 id="account-title" tabindex="-1" class="section-title shrink-0 outline-none">
          测试账号
        </h2>
        <span v-if="desk.accounts.length" class="total rounded-z bg-z-fill-tertiary px-1.5 py-0.5 text-z-xs font-bold tabular-nums text-z-text-secondary">{{ desk.accounts.length }}{{ desk.catalogMore ? '+' : '' }}</span>
        <span v-if="!compact" class="ml-1 truncate border-l border-z-border-secondary pl-3 text-z-sm text-z-text-secondary">
          {{ topics[desk.question].name }} · 显示所有配置的记录
        </span>
        <div class="ml-auto w-58 min-w-0">
          <ZInput
            v-model="search" :prefix-icon="Search" class="w-full" aria-label="搜索账号"
            placeholder="搜索账号或邮箱" clearable :disabled="!desk.accounts.length || desk.catalogBusy"
          />
        </div>
        <ZIconButton aria-label="刷新密钥、模型和账号" :loading="desk.catalogBusy" :disabled="!!desk.busy" @click="desk.refresh()">
          <RefreshCw :size="16" aria-hidden="true" />
        </ZIconButton>
      </header>

      <div v-if="hasAccounts || !compact" class="toolbar my-2.5 flex flex-wrap items-center gap-2">
        <div v-if="hasAccounts" class="filters flex items-center gap-1 text-z-sm text-z-text-secondary" role="group" aria-label="筛选账号">
          <button
            v-for="(label, key) in filters" :key="key" type="button" :aria-pressed="filter === key"
            class="inline-flex min-h-8 items-center gap-1.5 rounded-z px-2.5 font-emphasis hover:bg-z-fill-tertiary" @click="filter = key"
          >
            {{ label }} <span class="text-z-xs tabular-nums">{{ groups[key].length }}{{ desk.catalogMore && key !== 'selected' ? '+' : '' }}</span>
          </button>
        </div>
        <div v-if="!compact" class="ml-auto flex shrink-0 items-center gap-3">
          <span v-if="hasAccounts" class="shortcut text-z-xs text-z-text-secondary">
            <kbd class="mr-1 rounded-z-sm border border-z-border-secondary px-1.5 py-0.5 font-sans">Shift</kbd> 连选
          </span>
          <ZButton id="view-patrol" variant="link" size="small" type="primary" :icon="Radar" aria-label="自动巡检" @click="desk.navigate('patrol')">
            自动巡检 <span v-if="desk.alarms" class="rounded-z-sm bg-z-error-container px-1 text-z-xs text-z-error-on-container">{{ desk.alarms }}</span>
          </ZButton>
          <ZButton id="view-history" variant="link" size="small" type="primary" :icon="History" @click="desk.navigate('history')">
            全部记录 <ChevronRight :size="14" aria-hidden="true" />
          </ZButton>
        </div>
      </div>
      <div v-if="desk.catalogBusy" class="flex flex-1 items-center justify-center gap-2 text-z-text-secondary" role="status">
        <LoaderCircle :size="18" aria-hidden="true" class="animate-spin motion-reduce:animate-none" />
        正在读取账号与模型…
      </div>
      <div v-else-if="desk.catalogError" class="my-3 flex flex-1 flex-col items-center justify-center gap-4 rounded-z-lg bg-z-fill-alter p-4 text-center" role="alert">
        <p class="wrap-anywhere">
          {{ desk.catalogError }}
        </p>
        <ZButton :icon="RefreshCw" @click="desk.refresh()">
          重新加载
        </ZButton>
      </div>
      <ZEmpty v-else-if="!desk.accounts.length" :icon="Users" title="没有 OpenAI 账号" description="请先在账号管理中添加账号，然后刷新" class="flex-1 content-center" />
      <template v-else>
        <p v-if="desk.pagingError" role="alert" class="text-z-sm text-z-error-text">
          部分账号未加载 · {{ desk.pagingError }}
          <ZButton size="small" @click="desk.moreAccounts(needsAll)">
            重试
          </ZButton>
        </p>
        <p v-if="summaryError" role="alert" class="text-z-sm text-z-error-text">
          近期结果和巡检标记暂时不可用 · {{ summaryError }}
          <ZButton size="small" @click="reloadSummaries()">
            重试
          </ZButton>
        </p>
        <p v-if="available.length - checked > remaining" class="mb-2 text-z-sm text-z-text-secondary">
          <template v-if="remaining">
            全选将按当前顺序再勾选 {{ remaining }} 个账号，保留先前选择
          </template>
          <template v-else-if="desk.capacity">
            已达到队列上限，取消部分勾选后可更换账号
          </template>
          <template v-else>
            队列已满，等有账号完成后即可继续选择
          </template>
        </p>
        <div
          ref="list" class="account-list cp-scrollbar min-h-0 flex-1 overflow-y-auto outline-none"
          role="group" tabindex="-1" :aria-label="pages > 1 ? `账号列表，第 ${page} 页，共 ${pages} 页` : '账号列表'"
        >
          <div class="account-columns sticky top-0 z-10 grid min-h-9 items-center rounded-z bg-z-bg-layout text-z-sm font-emphasis text-z-text-secondary">
            <ZCheckbox
              class="bulk" :model-value="allChecked" :indeterminate="checked > 0 && !allChecked"
              :disabled="submitting || desk.pagingBusy || (!available.length && !partial) || (!checked && !remaining)"
              :aria-label="bulkLabel" @update:model-value="toggleAll"
            >
              <template #label>
                <span :title="bulkLabel">账号与状态</span>
              </template>
            </ZCheckbox>
            <span class="result-title truncate" :title="resultHint">本题最近结果</span>
            <ZPopover class="recent-title" role="tooltip" trigger="hover-click" placement="top" :show-after="300" :hide-after="50">
              <template #reference="{ id, open }">
                <button
                  type="button" class="flex min-h-7 cursor-help items-center gap-1 rounded-z-sm hover:text-z-primary-text"
                  aria-label="近 5 次记录说明" :aria-describedby="open ? id : undefined"
                >
                  近 5 次 <CircleHelp :size="13" aria-hidden="true" />
                  <span class="direction ml-1 text-z-xs font-normal">新 → 旧</span>
                </button>
              </template>
              <div class="max-w-[min(18rem,calc(100vw-2rem))] px-3 py-2.5 text-z-sm">
                <p>{{ resultHint }}</p>
                <p class="mt-1 text-z-text-secondary">
                  悬停在结果上可查看该次测试的配置。
                </p>
              </div>
            </ZPopover>
            <span class="text-center">{{ count ? '启动顺序' : '操作' }}</span>
          </div>
          <div v-if="!visible.length" class="grid justify-items-center gap-1 py-4 text-z-sm text-z-text-secondary">
            <span v-if="needsAll">{{ desk.pagingError ? '已加载的账号中没有匹配项' : '正在查找其余账号…' }}</span>
            <span v-else>{{ filter === 'occupied' && !search ? '当前没有占用中的账号' : '没有符合条件的账号' }}</span>
            <ZButton variant="link" type="primary" size="small" @click="resetFilters">
              显示全部账号
            </ZButton>
          </div>
          <AccountRow
            v-for="a in rows" :key="a.id" :account="a" :order="selected.get(a.id)" :records="records.get(a.id)"
            :disabled="submitting || !permitted(a, desk.occupied) || (!selected.has(a.id) && !remaining)"
            :expanded="expanded === a.id" :starting="runningId === a.id"
            @toggle="(value, range) => toggleRow(a.id, value, range)"
            @expand="expanded = expanded === a.id ? undefined : a.id"
            @show-queue="emit('showQueue', $event)"
            @start="submit(a.id)"
          />
        </div>
        <div v-if="pages > 1 || partial" class="mt-1 flex flex-wrap items-center justify-end gap-2 text-z-sm text-z-text-secondary">
          <span class="mr-auto" role="status">{{ desk.pagingBusy ? '正在加载更多账号…' : partial ? `已加载 ${visible.length} 个账号` : `共 ${visible.length} 个账号` }}</span>
          <ZButton size="small" :disabled="page <= 1" @click="changePage(page - 1)">
            上一页
          </ZButton>
          <span class="tabular-nums">{{ page }} / {{ Math.max(pages, 1) }}{{ partial ? '+' : '' }}</span>
          <ZButton size="small" :disabled="desk.pagingBusy || (page >= pages && (!partial || needsAll))" @click="changePage(page + 1)">
            下一页
          </ZButton>
        </div>
      </template>
      <footer v-if="!compact || !multiple" class="mt-1.5 flex flex-wrap items-center gap-2 border-t border-z-border-secondary pt-3">
        <button
          v-if="!compact" id="view-queue" type="button" class="flex min-h-9 items-center gap-2 rounded-z px-1 font-bold hover:bg-z-fill-alter"
          aria-label="队列与结果" :aria-description="`队列中有 ${desk.pending.length} 个账号`" aria-haspopup="dialog" @click="emit('showQueue')"
        >
          <Layers :size="16" aria-hidden="true" /> 测试队列
          <span v-if="desk.queue?.paused" class="rounded-z-sm bg-z-warning-container px-1.5 py-0.5 text-z-xs text-z-warning-on-container">已暂停 <template v-if="desk.pending.length">· {{ desk.pending.length }} 个</template></span>
          <span v-else-if="desk.pending.length" class="count">{{ desk.pending.length - queued }} 进行中 · {{ queued }} 排队</span>
          <span v-else-if="desk.queue?.patrolActive" class="count">巡检中</span>
          <span v-else class="rounded-z-sm bg-z-fill-alter px-1.5 py-0.5 text-z-xs font-emphasis text-z-text-secondary">
            {{ desk.loading ? '同步中' : '空闲' }}
          </span>
          <ChevronUp :size="14" class="text-z-text-secondary" aria-hidden="true" />
        </button>
        <span v-if="!compact" class="text-z-sm text-z-text-secondary">并行 {{ desk.concurrency }}</span>
        <div v-if="!multiple" class="selection-info flex flex-wrap items-center gap-x-2 gap-y-0.5" :class="{ 'ml-auto': !compact }">
          <template v-if="count">
            <span class="font-emphasis">已选 <b class="text-z-primary-text">{{ count }}</b></span>
            <button type="button" class="text-z-sm text-z-primary-text hover:underline" :disabled="submitting" @click="toggle(desk.selection, false)">
              清空
            </button>
          </template>
          <p class="text-z-sm text-z-text-secondary" role="status">
            <template v-if="!desk.capacity && desk.queue">
              队列已满
            </template>
            <template v-else-if="count">
              <span class="estimate">预计 </span>{{ desk.estimated }} 次请求
            </template>
            <template v-else>
              {{ questionLabel(desk) }} · 单测 {{ topics[desk.question].calls }} 次请求<span class="usage"> · 计入密钥用量</span>
            </template>
          </p>
        </div>
        <span v-else class="ml-auto text-z-sm text-z-text-secondary" role="status">已选 {{ count }} 个账号</span>
        <ZButton v-if="count === 1" :class="{ 'ml-auto': compact }" class="run-one" :icon="desk.pending.length ? ListPlus : Play" type="primary" :loading="submitting" :disabled="!desk.canStart" @click="submit()">
          {{ desk.pending.length ? '加入队列' : '开始测试' }}
        </ZButton>
      </footer>
    </ZCard>
    <BatchPlan v-if="multiple" :compact="compact" @submit="submit()" @remove="toggle($event, false)" />
  </div>
  <BatchConfirm v-if="confirm" @close="confirm = false" @confirm="submit()" />
</template>

<style scoped>
.work-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 12px;
  min-width: 0;
  min-height: 0;
}
.account-panel {
  container: accounts / inline-size;
}
.filters button[aria-pressed='true'] {
  background: var(--z-color-primary-container);
  color: var(--z-color-primary-text);
  font-weight: 700;
}
.account-list {
  --columns: minmax(0, 1.65fr) minmax(140px, 1fr) minmax(142px, 1fr) 112px;
  --column-gap: 12px;
  --inset: 12px;
  scroll-padding-top: 40px;
  flex-basis: auto;
}
.account-columns {
  grid-template-columns: var(--columns);
  column-gap: var(--column-gap);
  padding-inline: var(--inset);
}
.bulk {
  align-self: stretch;
  font-size: inherit;
  color: inherit;
}
@media (min-width: 880px) {
  .work-grid {
    align-self: start;
    grid-template-rows: minmax(0, 1fr);
    max-height: 100%;
    gap: 16px;
  }
  .work-grid.has-side {
    grid-template-columns: minmax(0, 1fr) clamp(310px, 30%, 420px);
  }
}
@container accounts (max-width: 800px) {
  .shortcut {
    display: none;
  }
  .account-list {
    --columns: minmax(0, 1.6fr) minmax(115px, 1fr) minmax(118px, 1fr) 102px;
    --inset: 8px;
    --column-gap: 8px;
  }
  .direction {
    display: none;
  }
}
@container accounts (max-width: 595px) {
  .account-list {
    --columns: minmax(0, 1fr) 125px;
    --inset: 6px;
    --column-gap: 6px;
  }
  .result-title,
  .recent-title,
  .shortcut {
    display: none;
  }
}
@container accounts (max-width: 370px) {
  .account-list {
    --columns: minmax(0, 1fr) 105px;
    --inset: 3px;
    --column-gap: 4px;
  }
  .usage,
  .estimate {
    display: none;
  }
  .run-one {
    padding-inline: 10px;
  }
  .selection-info {
    column-gap: 5px;
    font-size: var(--z-font-size-sm);
  }
}
@media (min-width: 880px) and (max-height: 700px) {
  .account-list {
    --row-height: 54px;
  }
  .toolbar {
    margin-block: 6px;
  }
}
@media (max-width: 879px) {
  .account-panel {
    overflow: visible;
    min-height: 20rem;
    padding: 12px;
  }
  .account-list {
    flex: 1 0 auto;
    overflow: visible;
    scroll-margin-top: 7rem;
  }
  .account-list :deep(input) {
    scroll-margin-block: 40px 76px;
  }
  footer {
    position: sticky;
    bottom: 0;
    z-index: 10;
    background: var(--z-card-bg);
    padding-block: 10px;
    margin-bottom: -10px;
  }
}
@media (max-width: 570px) {
  .filters button {
    padding-inline: 7px;
    gap: 4px;
  }
  .section-title {
    font-size: 1rem;
  }
}
@media (max-width: 350px) {
  header {
    gap: 4px;
  }
  header :deep(input::placeholder) {
    font-size: 11px;
  }
  .account-icon,
  .total {
    display: none;
  }
  .filters {
    gap: 0;
  }
  .filters button {
    padding-inline: 5px;
  }
}
</style>
