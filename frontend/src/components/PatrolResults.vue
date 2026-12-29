<script setup lang="ts">
import type { Health, PatrolFilter, PatrolRow } from '../patrol'
import { ZButton, ZCard, ZCheckbox, ZEmpty, ZInput, ZPagination, ZSegmented, ZSelect } from '@codex-proxy/ui'
import { Check, CircleAlert, RotateCcw, Search, X } from '@lucide/vue'
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from 'vue'
import { api } from '../api'
import { useQuery } from '../composables/useQuery'
import { useDesk } from '../desk'
import { efforts, formatTime, questionLabel } from '../display'
import { isAlarm, isRunning, states, tone } from '../patrol'

const emit = defineEmits<{ retest: [row: PatrolRow] }>()
const desk = useDesk()
const patrol = desk.patrol
const anchor = useTemplateRef('anchor')
const tab = ref('accounts')
const planId = ref(0)
const accountId = ref('')
const search = ref('')
const alarms = ref(false)
const page = ref(1)
const pageSize = ref(10)
const options = computed(() => [
  { label: '全部计划', value: 0 },
  ...patrol.data.plans.map(plan => ({ label: plan.config.name, value: plan.id })),
])
const filter = computed<PatrolFilter>(() => ({
  page: page.value,
  pageSize: pageSize.value,
  keyword: search.value.trim(),
  alarms: alarms.value,
  planId: planId.value || undefined,
  accountId: accountId.value || undefined,
}))
const active = computed(() => desk.canRead && desk.page === 'patrol')
const members = useQuery(() => active.value && tab.value === 'accounts'
  ? [
      desk.epoch,
      [desk.versions?.members, desk.versions?.patrolHistory],
      filter.value,
    ]
  : undefined, () => api.members(filter.value), 60)
const archive = useQuery(() => active.value && tab.value === 'history'
  ? [desk.epoch, desk.versions?.patrolHistory, filter.value]
  : undefined, () => api.patrolHistory(filter.value), 60)
const currentQuery = computed(() => tab.value === 'accounts'
  ? members
  : archive)
const total = computed(() => currentQuery.value.data.value?.total ?? 0)
const error = computed(() => currentQuery.value.error.value)
const loading = computed(() => currentQuery.value.loading.value)
const visible = computed(() => (members.data.value?.items ?? []).flatMap((item) => {
  const plan = patrol.data.plans.find(p => p.id === item.planId)
  if (!plan)
    return []
  return [
    { ...item, plan, health: (item.member.recent[0] ?? 'pending') as Health },
  ]
}))
const history = computed(() => archive.data.value?.items ?? [])
const target = computed(() => desk.accounts.find(a => a.id === accountId.value)?.name
  ?? history.value.find(e => e.job.account.id === accountId.value)?.job.account.name ?? accountId.value)

function focusResults() {
  anchor.value?.scrollIntoView({ block: 'start' })
  anchor.value?.focus({ preventScroll: true })
}

async function show(id = 0, account = '', onlyAlarms = false) {
  tab.value = account ? 'history' : 'accounts'
  planId.value = id
  accountId.value = account
  search.value = ''
  alarms.value = onlyAlarms
  page.value = 1
  await nextTick()
  focusResults()
}

function current(row: PatrolRow) {
  return desk.occupied.get(row.member.account.id)?.patrolId === row.plan.id
}
watch([
  tab,
  planId,
  accountId,
  search,
  alarms,
  pageSize,
], () => page.value = 1)
watch(() => currentQuery.value.data.value, (data) => {
  if (data)
    page.value = Math.max(1, Math.min(page.value, Math.ceil(data.total / pageSize.value)))
})
watch(options, (list) => {
  if (!list.some(item => item.value === planId.value))
    planId.value = 0
})
function focusAccount() {
  if (desk.page === 'patrol' && desk.patrolAccount) {
    void show(0, desk.patrolAccount)
    desk.patrolAccount = undefined
  }
}
onMounted(focusAccount)
watch(() => [desk.page, desk.patrolAccount], focusAccount)
defineExpose({ show })
</script>

<template>
  <ZCard class="grid min-w-0 gap-3" padding="compact">
    <header ref="anchor" class="flex scroll-mt-16 flex-wrap items-center gap-3 outline-none" tabindex="-1">
      <ZSegmented
        v-model="tab" aria-label="巡检结果视图"
        :options="[{ label: '账号状态', value: 'accounts' }, { label: '巡检历史', value: 'history' }]"
      />
      <span class="text-z-sm text-z-text-secondary" role="status">
        共 {{ total }} 条 · {{ tab === 'accounts' ? '按计划展示各账号最近 5 次' : `独立保留最近 ${patrol.data.historyLimit} 条记录` }}
      </span>
    </header>
    <div class="filters grid min-w-0 items-center gap-2">
      <ZInput v-model="search" :prefix-icon="Search" aria-label="查找巡检结果" placeholder="搜索账号名称或 ID" clearable />
      <ZSelect v-model="planId" aria-label="筛选巡检计划" :options="options" />
      <ZCheckbox v-model="alarms" aria-label="仅看异常">
        <template #label>
          仅看异常
        </template>
      </ZCheckbox>
      <button v-if="accountId" type="button" class="chip bg-z-primary-container text-z-primary-on-container" aria-label="取消账号筛选" @click="accountId = ''">
        <span class="truncate">{{ target }}</span><X :size="13" />
      </button>
    </div>
    <p v-if="error" role="alert" class="text-z-sm text-z-error-text">
      {{ error }}
      <ZButton size="small" @click="currentQuery.reload()">
        重试
      </ZButton>
    </p>
    <p v-else-if="loading && !total" role="status">
      正在读取巡检结果…
    </p>
    <ZEmpty
      v-else-if="!total" :title="alarms ? '没有符合条件的异常' : '暂无匹配结果'" surface="none" size="small"
      :description="tab === 'history' ? '完成巡检后可在此查看结果和报告' : '按计划选择账号，或修改筛选条件'"
    />
    <div v-else class="min-w-0">
      <div class="result-line headings rounded-z bg-z-fill-tertiary text-z-sm font-bold text-z-text-secondary">
        <span>账号 / 计划</span>
        <span>{{ tab === 'accounts' ? '状态' : '本次判定' }}</span>
        <span>{{ tab === 'accounts' ? '近 5 次 · 新 → 旧' : '题目 / 模型' }}</span>
        <span>结果 / 时间</span>
        <span>操作</span>
      </div>
      <template v-if="tab === 'accounts'">
        <div v-for="row in visible" :key="`${row.plan.id}-${row.member.account.id}`" class="result-line">
          <div class="min-w-0">
            <strong class="block truncate" :title="row.member.account.name">{{ row.member.account.name }}</strong>
            <span class="sub">{{ row.plan.config.name }}</span>
          </div>
          <div>
            <span class="chip" :class="tone(row.health)">{{ states[row.health] }}</span>
            <span v-if="current(row) || row.member.waiting" class="sub text-z-primary-text">{{ current(row) ? '巡检中' : '等待巡检' }}</span>
            <span v-else-if="row.member.streak" class="sub">连续 {{ row.member.streak }} 次</span>
          </div>
          <div>
            <div class="flex items-center gap-1" :aria-label="row.member.recent.map(s => states[s]).join('、')">
              <span v-for="(health, i) in row.member.recent" :key="i" class="grid size-5 place-items-center rounded-full" :class="tone(health)" :title="states[health]">
                <Check v-if="health === 'normal' || health === 'recovered'" :size="13" />
                <X v-else-if="isAlarm(health)" :size="13" />
                <CircleAlert v-else :size="13" />
              </span>
              <span v-for="i in 5 - row.member.recent.length" :key="`missing-${i}`" class="grid size-5 place-items-center text-z-text-tertiary">–</span>
            </div>
            <span v-if="row.member.baseline" class="sub" :title="row.member.baseline">基准 {{ row.member.baseline }}</span>
          </div>
          <button
            type="button" class="min-w-0 text-left enabled:hover:text-z-primary-text"
            :disabled="!row.orderedIds.includes(row.member.lastId ?? -1)" :aria-label="`查看 ${row.member.account.name} 的最近巡检报告`"
            :title="row.member.summary" @click="desk.openReport(row.member.lastId ?? -1, row.orderedIds)"
          >
            <span class="block truncate font-emphasis">{{ row.member.summary || '尚未巡检' }}</span>
            <span v-if="row.member.lastAt" class="sub">{{ formatTime(row.member.lastAt) }}</span>
          </button>
          <div class="flex items-center gap-2">
            <ZButton type="primary" size="small" variant="link" @click="show(row.plan.id, row.member.account.id)">
              历史
            </ZButton>
            <ZButton
              :icon="RotateCcw" size="small" :disabled="patrol.busy || isRunning(row.plan) || desk.occupied.has(row.member.account.id)"
              :aria-label="`复测 ${row.member.account.name}`" @click="emit('retest', row)"
            >
              复测
            </ZButton>
          </div>
        </div>
      </template>
      <template v-else>
        <div v-for="entry in history" :key="entry.job.id" class="result-line">
          <div class="min-w-0">
            <strong class="block truncate" :title="entry.job.account.name">{{ entry.job.account.name }}</strong>
            <span class="sub">{{ entry.planName }} · #{{ entry.job.batch }}</span>
          </div>
          <span class="chip" :class="tone(entry.health)">{{ states[entry.health] }}</span>
          <div class="min-w-0">
            <span class="font-emphasis">{{ questionLabel(entry.job) }}</span>
            <span class="sub">{{ entry.job.spec.model }} · {{ efforts[entry.job.spec.effort] }}</span>
          </div>
          <div class="min-w-0">
            <span class="block truncate font-emphasis" :title="entry.job.summary">{{ entry.job.summary }}</span>
            <span class="sub">{{ formatTime(entry.job.finishedAt, true) }}</span>
          </div>
          <ZButton size="small" type="primary" variant="link" aria-haspopup="dialog" @click="desk.openReport(entry.job.id, archive.data.value?.orderedIds ?? [])">
            查看报告
          </ZButton>
        </div>
      </template>
    </div>
    <ZPagination
      v-if="total > 10" v-model:current-page="page" v-model:page-size="pageSize" :page-sizes="[10, 20, 50]"
      :total="total" @current-change="focusResults" @size-change="focusResults"
    />
  </ZCard>
</template>

<style scoped>
.result-line {
  display: grid;
  grid-template-columns: minmax(0, 1.3fr) minmax(0, 0.82fr) minmax(7.25rem, 1fr) minmax(0, 1.35fr) 8.5rem;
  align-items: center;
  gap: 10px;
  padding: 12px;
}
.result-line + .result-line {
  border-bottom: 1px solid var(--z-color-border-secondary);
}
.result-line:last-child {
  border-bottom: 0;
}
.result-line > :last-child {
  justify-self: end;
}
.chip {
  display: inline-flex;
  width: fit-content;
  max-width: 100%;
  align-items: center;
  gap: 4px;
  border-radius: var(--z-border-radius-sm);
  padding: 3px 7px;
  font-size: var(--z-font-size-sm);
  font-weight: 650;
}
.sub {
  display: block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  margin-top: 3px;
  font-size: var(--z-font-size-sm);
  color: var(--z-color-text-secondary);
}
.filters {
  grid-template-columns: minmax(0, 1fr) minmax(0, 14rem) auto;
}
.filters > button {
  grid-column: 1 / -1;
}
@media (max-width: 770px) {
  .headings {
    display: none;
  }
  .result-line {
    grid-template-columns: minmax(0, 1fr) minmax(7.25rem, 1fr);
    padding-inline: 0;
  }
  .result-line > :nth-child(2) {
    justify-self: end;
    text-align: right;
  }
  .result-line > :last-child {
    grid-column: 1 / -1;
  }
  .filters {
    grid-template-columns: minmax(0, 1fr) auto;
  }
  .filters > :first-child {
    grid-column: 1 / -1;
  }
}
</style>
