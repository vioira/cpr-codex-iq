<script setup lang="ts">
import type { PatrolConfig, PlanDetail, Schedule } from '../patrol'
import type { Choice, Spec } from '../types'
import { ZButton, ZCard, ZCheckbox, ZInput, ZInputNumber, ZSegmented, ZSelect } from '@codex-proxy/ui'
import { ArrowLeft, CalendarClock, Gauge, Search, Users } from '@lucide/vue'
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { api, errorText } from '../api'
import { useDesk } from '../desk'
import { effortOptions, questions, topics } from '../display'
import { clockLabel, estimate, weekdays, zoneLabel } from '../patrol'
import { accountRestriction, matchAccount, toggleSelection } from '../selection'

const props = defineProps<{ original?: PlanDetail }>()
const emit = defineEmits<{ close: [id?: number] }>()
const desk = useDesk()
const old = props.original?.config
const name = ref(old?.name ?? '')
const spec = ref<Spec>({
  ...(old?.spec ?? desk.spec),
})
const kind = ref<Schedule['kind']>(old?.schedule.kind ?? 'interval')
const hours = ref(old?.schedule.kind === 'interval'
  ? old.schedule.hours
  : 6)
const at = ref(old && old.schedule.kind !== 'interval'
  ? clockLabel(old.schedule.minute)
  : '03:00')
const weekday = ref(old?.schedule.kind === 'weekly'
  ? old.schedule.weekday
  : 1)
const offset = ref(old?.offsetMinutes ?? -new Date().getTimezoneOffset())
const consecutive = ref(old?.consecutive ?? 2)
const minScore = ref(old?.minScore ?? 80)
const customLimit = ref(old?.dailyLimit)
const scope = ref(old?.scope.kind ?? (desk.selection.length ? 'selected' : 'all'))
const selected = ref(old?.scope.kind === 'selected'
  ? [...old.scope.accountIds]
  : [...desk.selection])
const catalog = shallowRef<Choice[]>([])
const models = ref<string[]>([])
const search = ref('')
const loading = ref(false)
const loadError = ref('')
const confirmed = ref(false)
const configError = ref('')
const questionOptions = questions.map(value => ({ label: topics[value].name, value }))
const weekOptions = weekdays.map((label, i) => ({ label, value: i + 1 }))
const zones = Array.from({ length: 105 }, (_, i) => i * 15 - 720).map(value => ({
  value,
  label: zoneLabel(value),
}))
const keyOptions = computed(() => desk.keys.map(key => ({ label: key.name, value: key.id, disabled: !key.enabled })))
const modelOptions = computed(() => models.value.map(value => ({ label: value, value })))
const available = computed(() => catalog.value.filter(a => a.enabled && a.allowed))
const availableIds = computed(() => new Set(available.value.map(a => a.id)))
const missing = computed(() => selected.value.filter(id => !availableIds.value.has(id)))
const visible = computed(() => catalog.value.filter(a => matchAccount(a, search.value)))
const visibleIds = computed(() => visible.value.filter(a => availableIds.value.has(a.id)).map(a => a.id))
const count = computed(() => scope.value === 'all'
  ? available.value.length
  : selected.value.length)
const calls = computed(() => topics[spec.value.question].calls)
const schedule = computed<Schedule>(() => {
  if (kind.value === 'interval')
    return { kind: 'interval', hours: hours.value }
  const minute = Number(at.value.slice(0, 2)) * 60 + Number(at.value.slice(3, 5))
  return kind.value === 'daily'
    ? { kind: 'daily', minute }
    : { kind: 'weekly', minute, weekday: weekday.value }
})
const limit = computed({
  get: () => customLimit.value ?? Math.min((desk.limits?.maxDaily ?? 10000), Math.max(calls.value, estimate(schedule.value, count.value, calls.value, 0).peak)),
  set: (n: number) => customLimit.value = n,
})
const usage = computed(() => estimate(schedule.value, count.value, calls.value, limit.value))
const valid = computed(() => name.value.trim() && spec.value.model && !loading.value && !loadError.value
  && count.value > 0 && count.value <= (desk.limits?.maxMembers ?? 1000)
  && (scope.value === 'all' || !missing.value.length)
  && (kind.value === 'interval' || at.value) && limit.value >= calls.value
  && (!props.original?.enabled || confirmed.value))

let generation = 0
async function load(changeKey: boolean) {
  const current = ++generation
  const key = spec.value.clientKeyId
  loading.value = true
  loadError.value = ''
  catalog.value = []
  if (!desk.visible)
    return
  try {
    if (!desk.keys.some(k => k.enabled && k.id === key)) {
      loadError.value = '原密钥不可用，请重新选择'
      return
    }
    if (changeKey) {
      const list = await api.models(key)
      if (current !== generation)
        return
      models.value = [
        ...new Set(list),
      ]
      if (!list.includes(spec.value.model))
        spec.value.model = ''
    }
    if (!spec.value.model) {
      loadError.value = '请为该密钥选择可用模型'
      return
    }
    const choices = await api.allAccounts(key, spec.value.model, () => current === generation)
    if (current === generation)
      catalog.value = choices
  }
  catch (e) {
    if (current === generation)
      loadError.value = errorText(e)
  }
  finally {
    if (current === generation)
      loading.value = false
  }
}

function changeKey(value?: string) {
  if (!value || value === spec.value.clientKeyId)
    return
  spec.value.clientKeyId = value
  models.value = []
  void load(true)
}
function changeModel(value?: string) {
  if (!value || value === spec.value.model)
    return
  spec.value.model = value
  void load(false)
}

function toggle(ids: string[], checked: boolean) {
  selected.value = toggleSelection(selected.value, ids, checked, 100)
}

async function save() {
  if (!valid.value)
    return
  const config: PatrolConfig = {
    name: name.value.trim(),
    spec: { ...spec.value, rp040: spec.value.question === 'pompeii' && spec.value.rp040 },
    scope: scope.value === 'all'
      ? { kind: 'all' }
      : { kind: 'selected', accountIds: selected.value },
    schedule: schedule.value,
    offsetMinutes: offset.value,
    dailyLimit: limit.value,
    consecutive: consecutive.value,
    minScore: minScore.value,
  }
  const id = await desk.patrol.change({
    action: 'save',
    id: props.original?.id,
    version: props.original?.version ?? desk.patrol.data.revision,
    config,
  })
  if (id)
    emit('close', id)
  else
    configError.value = desk.patrol.error
}
watch([
  spec,
  name,
  selected,
  scope,
  schedule,
  offset,
  consecutive,
  minScore,
  limit,
], () => {
  confirmed.value = false
  configError.value = ''
}, { deep: true })
// 编辑器需要完整目录。切到后台时结束当前游标遍历，恢复后重新核验配置。
watch(() => desk.visible, (visible) => {
  if (!loading.value)
    return
  if (visible)
    void load(true)
  else
    generation++
})
onMounted(() => {
  document.getElementById('app')?.scrollTo({ top: 0 })
  document.getElementById('plan-name')?.focus({ preventScroll: true })
  void load(true)
})
onUnmounted(() => generation++)
</script>

<template>
  <section class="grid min-w-0 gap-3" aria-labelledby="editor-title">
    <header class="flex flex-wrap items-center gap-3">
      <ZButton size="small" :icon="ArrowLeft" :disabled="desk.patrol.busy" @click="emit('close')">
        返回巡检
      </ZButton>
      <h1 id="editor-title" class="section-title">
        {{ original ? '编辑计划' : '新建巡检计划' }}
      </h1>
    </header>
    <div class="editor-grid">
      <ZCard class="grid min-w-0 content-start gap-4" padding="compact">
        <h2 class="group-title">
          <CalendarClock :size="17" /> 测评与周期
        </h2>
        <div class="fields">
          <div class="field sm:col-span-2">
            <span>计划名称</span>
            <ZInput id="plan-name" v-model="name" aria-label="计划名称" :maxlength="40" placeholder="例如 日常推理检测" />
          </div>
          <div class="field">
            <span>客户端密钥</span>
            <ZSelect :model-value="spec.clientKeyId || undefined" :options="keyOptions" aria-label="巡检密钥" filterable @update:model-value="changeKey" />
          </div>
          <div class="field">
            <span>模型</span>
            <ZSelect :model-value="spec.model || undefined" :options="modelOptions" aria-label="巡检模型" filterable :disabled="!models.length" @update:model-value="changeModel" />
          </div>
          <div class="field">
            <span>题目</span>
            <ZSelect v-model="spec.question" :options="questionOptions" aria-label="巡检题目" />
          </div>
          <div class="field">
            <span>推理强度</span>
            <ZSelect v-model="spec.effort" :options="effortOptions" aria-label="巡检推理强度" />
          </div>
          <div v-if="spec.question === 'pompeii'" class="field">
            <span>题图</span>
            <ZSelect
              aria-label="巡检题图" :model-value="spec.rp040 ? 'rp040' : 'garden'"
              :options="[{ label: '花园壁画', value: 'garden' }, { label: 'RP040 v3', value: 'rp040' }]"
              @update:model-value="spec.rp040 = $event === 'rp040'"
            />
          </div>
          <div v-if="spec.question === 'pompeii'" class="field">
            <span>F1 低于此值计为异常</span>
            <ZInputNumber v-model="minScore" aria-label="F1 阈值" :min="1" :max="100" :precision="0" unit="%" />
          </div>
        </div>
        <div class="fields border-t border-z-border-secondary pt-4">
          <div class="field">
            <span>执行周期</span>
            <ZSelect
              v-model="kind" aria-label="执行周期"
              :options="[{ value: 'interval', label: '按间隔' }, { value: 'daily', label: '每天' }, { value: 'weekly', label: '每周' }]"
            />
          </div>
          <div v-if="kind === 'interval'" class="field">
            <span>间隔小时数</span>
            <ZInputNumber v-model="hours" aria-label="间隔小时数" :precision="0" :min="1" :max="168" />
          </div>
          <div v-if="kind === 'weekly'" class="field">
            <span>星期</span>
            <ZSelect v-model="weekday" aria-label="星期" :options="weekOptions" />
          </div>
          <div v-if="kind !== 'interval'" class="field">
            <span>执行时间</span>
            <input v-model="at" type="time" aria-label="执行时间" required class="clock rounded-z border border-z-border bg-z-bg-container px-3 text-z-text">
          </div>
          <div class="field">
            <span>计划时区</span>
            <ZSelect v-model="offset" aria-label="计划时区" filterable :options="zones" />
          </div>
          <div v-if="spec.question !== 'pelican'" class="field">
            <span>连续异常次数</span>
            <ZInputNumber v-model="consecutive" aria-label="连续异常次数" :precision="0" :min="1" :max="10" />
          </div>
        </div>
        <p class="note">
          <template v-if="spec.question === 'fingerprint'">
            三轮有效且第一名概率 ≥ 80% 时，推测的 GPT 版本低于请求版本就立即标记「疑似降智」，不计入基准。其余符合条件的结果以首次为基准，连续 {{ consecutive }} 次出现同一新模型时提示「疑似模型变化」。
          </template>
          <template v-else-if="spec.question === 'pelican'">
            保存生成的 SVG，需人工查看绘制效果。
          </template>
          <template v-else>
            连续 {{ consecutive }} 次{{ spec.question === 'candy' ? '答错' : '低于阈值' }}时提示异常，下一次通过后标记恢复。请求失败单独记录。
          </template>
          <span v-if="old">修改测评配置或判定规则会重置账号统计，原报告仍可查看。</span>
        </p>
      </ZCard>
      <div class="grid min-w-0 content-start gap-3">
        <ZCard class="grid min-w-0 gap-3" padding="compact">
          <h2 class="group-title">
            <Users :size="17" /> 巡检范围
          </h2>
          <ZSegmented v-model="scope" aria-label="巡检范围" :options="[{ label: '全部可用账号', value: 'all' }, { label: '指定账号', value: 'selected' }]" />
          <p v-if="loading" role="status" class="note">
            正在核对密钥和账号权限…
          </p>
          <div v-else-if="loadError" role="alert" class="flex flex-wrap items-center gap-2 text-z-sm text-z-error-text">
            {{ loadError }}
            <ZButton size="small" @click="load(true)">
              重新读取
            </ZButton>
          </div>
          <template v-else-if="scope === 'all'">
            <p class="note">
              当前 <strong class="text-z-text">{{ available.length }}</strong> 个可用账号。每轮重新读取，自动纳入新增账号，跳过已占用、停用和受限账号。
            </p>
            <p v-if="count > (desk.limits?.maxMembers ?? 1000)" role="alert" class="text-z-sm text-z-error-text">
              超过 {{ (desk.limits?.maxMembers ?? 1000) }} 个账号，请改用指定账号。
            </p>
          </template>
          <template v-else>
            <ZInput v-model="search" :prefix-icon="Search" aria-label="搜索巡检账号" placeholder="搜索名称、邮箱或账号 ID" clearable />
            <div class="flex flex-wrap items-center gap-2 text-z-sm">
              <span class="mr-auto">已选 {{ selected.length }} / 100</span>
              <ZButton size="small" variant="link" :disabled="!visibleIds.length || selected.length >= 100" @click="toggle(visibleIds, true)">
                选择匹配账号
              </ZButton>
              <ZButton size="small" variant="link" :disabled="!selected.length" @click="selected = []">
                清空
              </ZButton>
            </div>
            <div v-if="missing.length" class="text-z-sm text-z-warning-text" role="alert">
              有 {{ missing.length }} 个已选账号不可用
              <ZButton size="small" variant="link" @click="toggle(missing, false)">
                移除受限账号
              </ZButton>
            </div>
            <div class="cp-scrollbar grid max-h-52 gap-1 overflow-y-auto">
              <ZCheckbox
                v-for="a in visible" :key="a.id" :model-value="selected.includes(a.id)"
                :disabled="!selected.includes(a.id) && (!availableIds.has(a.id) || selected.length >= 100)"
                :aria-label="a.name || a.id" @update:model-value="toggle([a.id], $event)"
              >
                <template #label>
                  <span class="block truncate text-z-sm" :title="a.name || a.id">{{ a.name || a.id }} {{ accountRestriction(a)?.label }}</span>
                </template>
              </ZCheckbox>
              <p v-if="!visible.length" class="note">
                没有匹配的账号
              </p>
            </div>
          </template>
        </ZCard>
        <ZCard class="grid min-w-0 gap-3" padding="compact">
          <h2 class="group-title">
            <Gauge :size="17" /> 请求用量
          </h2>
          <dl class="grid grid-cols-3 gap-1 rounded-z-lg bg-z-fill-alter p-3 tabular-nums">
            <div v-for="[label, value] in [['每轮', usage.round], ['单日最多', usage.peak], ['30 天预计', usage.month]]" :key="label" class="min-w-0">
              <dt class="note">
                {{ label }}
              </dt>
              <dd class="mt-1 font-bold wrap-anywhere">
                {{ value }} 次
              </dd>
            </div>
          </dl>
          <div class="field">
            <span>每日请求上限</span>
            <ZInputNumber v-model="limit" aria-label="每日请求上限" :min="calls" :max="(desk.limits?.maxDaily ?? 10000)" :precision="0" />
          </div>
          <p class="note">
            按当前名单预估，未扣除上限。每个账号预留 {{ calls }} 次请求，立即巡检与复测也计入上限。失败或停止不返还预留额度。每天按计划时区的零点重置。
          </p>
          <p v-if="limit < calls" role="alert" class="text-z-sm text-z-error-text">
            该题每个账号需要 {{ calls }} 次请求，请提高每日上限。
          </p>
          <p v-if="usage.capped" class="text-z-sm text-z-warning-text">
            当前上限每天最多可测 {{ Math.floor(limit / calls) }} 个账号次，额度不足时跳过剩余账号。
          </p>
          <p v-if="spec.effort === 'persistent'" class="text-z-sm text-z-warning-text">
            持续推理可能消耗较多额度，每轮仍限 30 分钟。
          </p>
        </ZCard>
      </div>
    </div>
    <footer class="sticky bottom-0 z-10 flex flex-wrap items-center justify-end gap-2 border-t border-z-border-secondary bg-z-bg-container p-3">
      <p v-if="configError" class="basis-full text-z-sm text-z-error-text" role="alert">
        {{ configError }}
      </p>
      <ZCheckbox v-if="original?.enabled" v-model="confirmed" aria-label="确认新配置" class="mr-auto basis-full sm:basis-auto">
        <template #label>
          计划已启用，已核对新配置和用量
        </template>
      </ZCheckbox>
      <span v-else class="note mr-auto basis-full sm:basis-auto">保存后保持暂停，启用前可核对请求量。</span>
      <ZButton :disabled="desk.patrol.busy" @click="emit('close')">
        取消
      </ZButton>
      <ZButton type="primary" :loading="desk.patrol.busy" :disabled="!valid" @click="save">
        保存计划
      </ZButton>
    </footer>
  </section>
</template>

<style scoped>
.editor-grid,
.fields {
  display: grid;
  min-width: 0;
  grid-template-columns: minmax(0, 1fr);
  gap: 14px;
}
.field {
  display: grid;
  min-width: 0;
  align-content: start;
  gap: 6px;
  font-size: var(--z-font-size-sm);
  font-weight: 600;
}
.field > * {
  min-width: 0;
}
.group-title {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 1rem;
  font-weight: 700;
}
.group-title svg {
  color: var(--z-color-primary-text);
}
.clock {
  min-height: 36px;
  font: inherit;
}
.note {
  font-size: var(--z-font-size-sm);
  color: var(--z-color-text-secondary);
  line-height: 1.6;
}
@media (min-width: 640px) {
  .fields {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@media (min-width: 880px) {
  .editor-grid {
    grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
  }
}
@media (max-width: 928px) {
  .editor-grid {
    padding-inline-start: 32px;
  }
}
</style>
