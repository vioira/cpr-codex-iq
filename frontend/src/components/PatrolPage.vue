<script setup lang="ts">
import type { Member, PatrolAction, Plan, PlanDetail } from '../patrol'
import { ZButton, ZCard, ZDialog, ZEmpty, ZIconButton } from '@codex-proxy/ui'
import { ArrowLeft, CalendarClock, CircleCheck, Clock3, ListChecks, Pause, Pencil, Play, Plus, Radar, Square, Trash2 } from '@lucide/vue'
import { computed, nextTick, ref, shallowRef, useTemplateRef } from 'vue'
import { api, errorText } from '../api'
import { useDesk } from '../desk'
import { efforts, questionLabel, topics } from '../display'
import { estimate, isRunning, pendingCount, planTime, scheduleLabel, zoneLabel } from '../patrol'
import PatrolEditor from './PatrolEditor.vue'
import PatrolResults from './PatrolResults.vue'

type Operation = 'enable' | 'disable' | 'run' | 'retest' | 'stop' | 'delete'
const prompts = {
  enable: ['启用巡检计划', '确认启用'],
  disable: ['暂停巡检计划', '确认暂停'],
  run: ['立即巡检', '确认巡检'],
  retest: ['复测账号', '确认复测'],
  stop: ['停止本轮巡检', '确认停止'],
  delete: ['删除巡检计划', '确认删除'],
} as const
const desk = useDesk()
const patrol = desk.patrol
const editor = shallowRef<{ original?: PlanDetail }>()
const results = useTemplateRef('results')
const saved = ref('')
const confirm = shallowRef<{ op: Operation, plan: Plan, member?: Member }>()
const usage = computed(() => {
  const item = confirm.value
  if (!item)
    return
  const { config, count } = item.plan
  return estimate(config.schedule, item.member ? 1 : count, topics[config.spec.question].calls, config.dailyLimit)
})
const stats = computed(() => {
  const counts = patrol.data.stats
  return [
    { name: '巡检账号', value: counts.total },
    { name: '正常或已恢复', value: counts.normal, tone: 'text-z-success-text' },
    {
      name: '异常',
      value: counts.alarms,
      tone: counts.alarms ? 'text-z-error-text' : '',
    },
    { name: '待观察或复核', value: counts.review },
    { name: '待巡检', value: counts.pending },
  ]
})

async function edit(id: number) {
  if (patrol.busy)
    return
  patrol.busy = true
  patrol.error = ''
  saved.value = ''
  try {
    const original = await api.plan(id)
    if (desk.page === 'patrol')
      editor.value = { original }
  }
  catch (e) {
    patrol.error = errorText(e)
  }
  finally {
    patrol.busy = false
  }
}

function keyName(plan: Plan) {
  return desk.keys.find(k => k.id === plan.config.spec.clientKeyId)?.name ?? '原密钥不可用'
}

function request(op: Operation, plan: Plan, member?: Member) {
  patrol.error = ''
  saved.value = ''
  confirm.value = { op, plan, member }
}
function action(op: Operation, plan: Plan, member?: Member): PatrolAction {
  const { id, version } = plan
  switch (op) {
    case 'delete': return { action: 'delete', id, version }
    case 'stop': return { action: 'stop', id, batch: plan.last!.batch }
    case 'enable':
    case 'disable': return {
      action: 'setEnabled',
      id,
      version,
      enabled: op === 'enable',
    }
    default: return {
      action: 'run',
      id,
      version,
      accountId: member?.account.id,
    }
  }
}
async function accept() {
  if (!confirm.value)
    return
  const { op, plan, member } = confirm.value
  if (await patrol.change(action(op, plan, member))) {
    confirm.value = undefined
    if (op === 'run' || op === 'retest')
      saved.value = `已提交「${plan.config.name}」${member ? '的单账号复测' : '的本轮巡检'}`
  }
}
async function closeEditor(id?: number) {
  const enabled = editor.value?.original?.enabled
  editor.value = undefined
  if (id)
    saved.value = enabled ? '计划已更新，后续按新配置执行' : '已保存为暂停状态。可立即巡检一次，或启用定时执行。'
  await nextTick()
  document.getElementById('app')?.scrollTo({ top: 0 })
  document.getElementById(id
    ? `plan-${id}`
    : 'patrol-title')?.focus({ preventScroll: true })
}
</script>

<template>
  <PatrolEditor v-if="editor" :original="editor.original" @close="closeEditor" />
  <section v-else class="grid min-w-0 gap-3" data-page="patrol" aria-labelledby="patrol-title">
    <header class="sticky top-0 z-10 flex flex-wrap items-center gap-2 bg-z-bg-layout pb-1">
      <ZButton :icon="ArrowLeft" size="small" @click="desk.navigate('home')">
        返回测评
      </ZButton>
      <h1 id="patrol-title" class="section-title mr-auto outline-none" tabindex="-1">
        自动巡检
      </h1>
      <ZButton
        :icon="Plus" type="primary" size="small" :disabled="patrol.busy || patrol.loading || !!patrol.syncError || patrol.data.plans.length >= patrol.data.maxPlans"
        @click="editor = {}; saved = ''; patrol.error = ''"
      >
        新建计划
      </ZButton>
    </header>
    <div v-if="patrol.syncError" role="alert" class="rounded-z bg-z-error-container p-3 text-z-error-on-container">
      {{ patrol.syncError }}
      <ZButton size="small" @click="patrol.refresh()">
        刷新巡检
      </ZButton>
    </div>
    <p v-if="patrol.error && !editor && !confirm" role="alert" class="text-z-sm text-z-error-text">
      {{ patrol.error }}
    </p>
    <p v-if="saved" role="status" class="flex items-center gap-2 rounded-z bg-z-success-container px-3 py-2 text-z-sm text-z-success-on-container">
      <CircleCheck :size="16" class="shrink-0" /> {{ saved }}
    </p>
    <div v-if="desk.queue?.paused" class="flex flex-wrap items-center gap-2 rounded-z bg-z-warning-container p-3 text-z-sm text-z-warning-on-container">
      队列已暂停，巡检与手动测试将在继续后启动。
      <ZButton size="small" :disabled="!!desk.busy" @click="desk.control({ action: 'resume' })">
        继续队列
      </ZButton>
    </div>
    <ZCard v-if="!patrol.data.plans.length" class="grid min-h-56 min-w-0 place-items-center" padding="compact">
      <ZEmpty :icon="Radar" :title="patrol.loading ? '读取计划中…' : '还没有巡检计划'" description="选择账号和题目，按间隔、每天或每周在后台执行。新计划默认暂停。" surface="none" />
    </ZCard>
    <template v-else>
      <ZCard padding="compact">
        <dl class="stats grid grid-cols-5 gap-2">
          <div v-for="item in stats" :key="item.name" class="grid content-start gap-1">
            <dt class="text-z-sm text-z-text-secondary">
              {{ item.name }}
            </dt>
            <dd class="text-xl font-heavy tabular-nums" :class="item.tone">
              <button v-if="item.name === '异常' && item.value" class="underline decoration-dotted underline-offset-4" type="button" aria-label="查看异常账号" @click="results?.show(0, '', true)">
                {{ item.value }}
              </button>
              <template v-else>
                {{ item.value }}
              </template>
            </dd>
          </div>
        </dl>
      </ZCard>
      <div class="flex flex-wrap items-center gap-2 text-z-sm text-z-text-secondary">
        <h2 class="mr-auto text-base font-bold text-z-text">
          巡检计划 <span class="text-z-sm font-normal text-z-text-secondary">{{ patrol.data.plans.length }} / {{ patrol.data.maxPlans }}</span>
        </h2>
        <span>后台执行 · 手动优先 · 并行 {{ desk.concurrency }}</span>
      </div>
      <div class="plans">
        <ZCard v-for="plan in patrol.data.plans" :id="`plan-${plan.id}`" :key="plan.id" padding="compact" class="plan grid min-w-0 content-start gap-3 outline-none" tabindex="-1">
          <header class="flex min-w-0 items-center gap-2">
            <span class="grid size-8 shrink-0 place-items-center rounded-z" :class="topics[plan.config.spec.question].tone">
              <component :is="topics[plan.config.spec.question].icon" :size="17" aria-hidden="true" />
            </span>
            <h3 class="mr-auto min-w-0 truncate font-bold" :title="plan.config.name">
              {{ plan.config.name }}
            </h3>
            <span class="shrink-0 text-z-sm font-emphasis" :class="plan.enabled ? 'text-z-success-text' : 'text-z-text-secondary'">
              {{ plan.enabled ? '已启用' : '已暂停' }}
            </span>
            <ZButton size="small" :icon="plan.enabled ? Pause : CalendarClock" :disabled="patrol.busy" @click="request(plan.enabled ? 'disable' : 'enable', plan)">
              {{ plan.enabled ? '暂停' : '启用' }}
            </ZButton>
          </header>
          <div class="grid min-w-0 gap-1 text-z-sm wrap-anywhere">
            <p class="font-emphasis">
              {{ questionLabel(plan.config) }} · {{ plan.config.spec.model }} · {{ efforts[plan.config.spec.effort] }}
            </p>
            <p class="text-z-text-secondary">
              {{ keyName(plan) }} · {{ plan.config.scope.kind === 'all' ? '全部可用' : '指定账号' }} · {{ plan.count }} 个账号
            </p>
            <p class="flex flex-wrap items-center gap-x-2 text-z-text-secondary">
              <Clock3 :size="14" />{{ scheduleLabel(plan.config) }} · {{ zoneLabel(plan.config.offsetMinutes) }}
              <span v-if="plan.nextAt">下次 {{ planTime(plan.nextAt, plan.config.offsetMinutes) }}</span>
            </p>
            <p class="text-z-text-secondary">
              今日已预留 {{ plan.used }} / {{ plan.config.dailyLimit }} 次请求
              <span v-if="plan.used + topics[plan.config.spec.question].calls > plan.config.dailyLimit" class="text-z-warning-text"> · 额度不足</span>
            </p>
          </div>
          <div class="grid min-h-12 content-center gap-1 rounded-z bg-z-fill-alter px-3 py-2 text-z-sm text-z-text-secondary">
            <template v-if="plan.last">
              <div class="flex flex-wrap items-center gap-x-2">
                <b v-if="isRunning(plan)" class="text-z-primary-text">巡检中 · 剩余 {{ pendingCount(plan.last) }} 个</b>
                <span v-else>上次 {{ planTime(plan.last.startedAt, plan.config.offsetMinutes) }}</span>
                <span>完成 {{ plan.last.finished }} / {{ plan.last.total }}</span>
                <span v-if="plan.last.alarms" class="text-z-error-text">异常 {{ plan.last.alarms }}</span>
              </div>
              <p v-if="plan.last.error" class="text-z-error-text">
                {{ plan.last.error }}
              </p>
              <div v-if="plan.last.occupied || plan.last.unavailable || plan.last.limited || plan.last.cancelled" class="flex flex-wrap gap-x-2">
                <span v-if="plan.last.occupied">占用跳过 {{ plan.last.occupied }}</span>
                <span v-if="plan.last.unavailable">不可用 {{ plan.last.unavailable }}</span>
                <span v-if="plan.last.limited">额度跳过 {{ plan.last.limited }}</span>
                <span v-if="plan.last.cancelled">停止或中断 {{ plan.last.cancelled }}</span>
              </div>
            </template>
            <span v-else>尚未执行</span>
          </div>
          <footer class="flex flex-wrap items-center gap-1 sm:gap-2">
            <ZButton v-if="isRunning(plan)" type="danger" variant="plain" size="small" :icon="Square" :disabled="patrol.busy" @click="request('stop', plan)">
              停止本轮
            </ZButton>
            <ZButton v-else type="primary" variant="plain" size="small" :icon="Play" :disabled="patrol.busy" @click="request('run', plan)">
              立即巡检
            </ZButton>
            <ZButton class="mr-auto" size="small" variant="text" :icon="ListChecks" @click="results?.show(plan.id)">
              查看结果
            </ZButton>
            <ZIconButton :aria-label="`编辑 ${plan.config.name}`" title="编辑计划" size="small" :disabled="patrol.busy || isRunning(plan)" @click="edit(plan.id)">
              <Pencil :size="15" />
            </ZIconButton>
            <ZIconButton :aria-label="`删除 ${plan.config.name}`" title="删除计划" size="small" :disabled="patrol.busy || isRunning(plan)" @click="request('delete', plan)">
              <Trash2 :size="15" />
            </ZIconButton>
          </footer>
        </ZCard>
      </div>
    </template>
    <PatrolResults v-if="patrol.data.plans.length || patrol.data.historyCount" ref="results" @retest="request('retest', $event.plan, $event.member)" />
    <ZDialog
      v-if="confirm" :title="prompts[confirm.op][0]" :model-value="true" width="30rem" :draggable="false"
      :before-close="() => !patrol.busy" @closed="confirm = undefined"
    >
      <div class="grid gap-2 wrap-anywhere">
        <strong>{{ confirm.plan.config.name }}<template v-if="confirm.member"> · {{ confirm.member.account.name }}</template></strong>
        <p v-if="confirm.op === 'delete'">
          将永久删除该计划和账号统计，已归档的巡检历史仍可查看。
        </p>
        <p v-else-if="confirm.op === 'stop'">
          将停止本轮的运行中和待巡检账号，保留后续计划。已发出的请求可能产生用量。
        </p>
        <p v-else-if="confirm.op === 'disable'">
          暂停后续自动巡检，当前正在执行的巡检会继续。
        </p>
        <template v-else-if="usage">
          <p>{{ questionLabel(confirm.plan.config) }} · {{ confirm.plan.config.spec.model }} · {{ efforts[confirm.plan.config.spec.effort] }}</p>
          <p v-if="confirm.op === 'enable'">
            {{ scheduleLabel(confirm.plan.config) }} · {{ zoneLabel(confirm.plan.config.offsetMinutes) }}。预计每轮 {{ usage.round }} 次，单日最多 {{ usage.peak }} 次，30 天约 {{ usage.month }} 次请求。
          </p>
          <p v-else>
            本次预计 {{ usage.round }} 次请求，复用当前计划判定规则，不改变定时安排。
          </p>
          <p class="text-z-sm text-z-text-secondary">
            按已保存名单预估。{{ !confirm.member && confirm.plan.config.scope.kind === 'all' ? '每轮自动纳入新增可用账号。' : '' }}实际请求计入「{{ keyName(confirm.plan) }}」的用量，每日上限 {{ confirm.plan.config.dailyLimit }} 次，今日已预留 {{ confirm.plan.used }} 次。已预留的额度在失败或停止后不返还。
          </p>
          <p v-if="confirm.op !== 'enable' && usage.round > confirm.plan.config.dailyLimit - confirm.plan.used" class="text-z-sm text-z-warning-text">
            按今日剩余额度，最多还能测 {{ Math.max(0, Math.floor((confirm.plan.config.dailyLimit - confirm.plan.used) / topics[confirm.plan.config.spec.question].calls)) }} 个账号。
          </p>
          <p v-if="confirm.plan.config.spec.effort === 'persistent'" class="text-z-sm text-z-warning-text">
            持续推理可能消耗较多额度。
          </p>
        </template>
        <p v-if="patrol.error" role="alert" class="text-z-sm text-z-error-text">
          {{ patrol.error }}
        </p>
      </div>
      <template #footer="{ close }">
        <ZButton :disabled="patrol.busy" @click="close">
          返回
        </ZButton>
        <ZButton :type="['delete', 'stop'].includes(confirm.op) ? 'danger' : 'primary'" :loading="patrol.busy" @click="accept">
          {{ prompts[confirm.op][1] }}
        </ZButton>
      </template>
    </ZDialog>
  </section>
</template>

<style scoped>
.plans {
  display: grid;
  gap: 12px;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 28rem), 1fr));
}
.stats {
  padding: 4px 8px;
}
@media (min-width: 820px) {
  .plan:only-child {
    grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
  }
  .plan:only-child > header,
  .plan:only-child > footer {
    grid-column: 1 / -1;
  }
}
@media (max-width: 928px) {
  section[data-page='patrol'] > :not(header) {
    margin-left: 32px;
  }
}
@media (max-width: 370px) {
  .plan > footer {
    gap: 2px;
  }
  .plan > footer :deep(button:not([aria-label])) {
    min-width: 0;
    padding-inline: 6px;
  }
  .plan > footer :deep(button:not([aria-label]) svg) {
    display: none;
  }
}
@media (max-width: 660px) {
  .stats {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    padding: 0;
    row-gap: 12px;
  }
}
@media (max-width: 350px) {
  .stats {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
