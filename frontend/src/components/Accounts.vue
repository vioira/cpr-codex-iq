<script setup lang="ts">
import type { Choice } from '../types'
import { ZAvatar, ZButton, ZCard, ZCheckbox, ZEmpty, ZIconButton, ZInput } from '@codex-proxy/ui'
import { ListPlus, LoaderCircle, LockKeyhole, Play, RefreshCw, Search, Users } from '@lucide/vue'
import { computed, nextTick, ref, toRef, watch } from 'vue'
import { useDesk } from '../desk'
import { questionLabel, statuses, topics } from '../display'
import { matchAccount, permitted, toggleSelection } from '../selection'

const desk = useDesk()
const search = toRef(desk, 'accountSearch')
const chosenOnly = toRef(desk, 'chosenOnly')
const confirm = ref(false)
const pageSize = 50
const page = ref(1)
const count = computed(() => desk.selection.length)
const selected = computed(() => new Map(desk.selection.map((id, i) => [id, i + 1])))
const visible = computed(() => desk.accounts.filter(a => matchAccount(a, search.value)
  && (!chosenOnly.value || selected.value.has(a.id))))
const available = computed(() => visible.value.filter(a => permitted(a, desk.occupied)).map(a => a.id))
const rows = computed(() => visible.value.slice((page.value - 1) * pageSize, page.value * pageSize))
const pages = computed(() => Math.ceil(visible.value.length / pageSize))
const remaining = computed(() => Math.max(0, desk.capacity - count.value))
const list = ref<HTMLElement>()
const checked = computed(() => available.value.filter(id => selected.value.has(id)).length)
const allChecked = computed(() => checked.value > 0 && checked.value === available.value.length)
const atLimit = computed(() => !remaining.value && checked.value > 0 && !allChecked.value)
const bulkLabel = computed(() => atLimit.value
  ? `取消勾选 (${checked.value})`
  : `${search.value ? '全选匹配' : '全选可用'} (${available.value.length})`)
watch([
  search,
  chosenOnly,
  () => desk.model,
  () => desk.clientKeyId,
], () => page.value = 1)
watch(pages, n => page.value = Math.max(1, Math.min(page.value, n)))
watch([page, search, chosenOnly], () => list.value?.scrollTo({ top: 0 }))
const clickLabel = computed(() => desk.pending.length
  ? '加入队列'
  : count.value > 1
    ? '批量测试'
    : '开始测试')
const submitting = computed(() => desk.busy === 'submit')
const previewNames = computed(() => {
  const names = new Map(desk.accounts.map(row => [row.id, row.name]))
  const first = desk.selection.slice(0, 3).map(id => names.get(id)).join('、')
  return first + (count.value > 3
    ? ` 等 ${count.value} 个账号`
    : '')
})
const accents = [
  'avatar-blue',
  'avatar-green',
  'avatar-amber',
  'avatar-red',
]
function avatar(id: string) {
  const n = Array.from(id).reduce((sum, c) => sum + c.charCodeAt(0), 0)
  return accents[n % accents.length]
}

function toggle(ids: string[], value: boolean) {
  desk.selection = toggleSelection(desk.selection, ids, value, desk.capacity)
  desk.actionError = ''
}

function locked(a: Choice) {
  const active = desk.occupied.get(a.id)
  if (active)
    return `${questionLabel(active)} · ${statuses[active.status]}`
  if (!a.enabled)
    return '已停用'
  if (!a.allowed)
    return '无权限'
  return ''
}

watch(() => [
  desk.question,
  desk.model,
  desk.clientKeyId,
  desk.effort,
  desk.rp040,
  desk.concurrency,
  desk.selection,
], () => {
  confirm.value = false
  if (!count.value)
    chosenOnly.value = false
})

async function submit() {
  if (!desk.canStart)
    return
  if (count.value > 1 && !confirm.value) {
    confirm.value = true
    await nextTick()
    document.getElementById('batch-confirm')?.focus()
    return
  }
  if (await desk.start()) {
    confirm.value = false
    search.value = ''
    await nextTick()
    if (window.matchMedia('(max-width: 879px)').matches)
      document.getElementById('queue')?.scrollIntoView({ block: 'start' })
  }
}
</script>

<template>
  <ZCard class="account-panel flex min-w-0 flex-col" padding="compact" aria-labelledby="account-title">
    <header class="mb-3 flex items-center gap-2">
      <h2 id="account-title" tabindex="-1" class="section-title shrink-0 outline-none">
        选择账号
      </h2>
      <div class="ml-auto w-56 min-w-0">
        <ZInput
          v-model="search" :prefix-icon="Search" class="w-full" aria-label="搜索账号"
          placeholder="搜索账号或邮箱" clearable :disabled="!desk.accounts.length || desk.catalogBusy"
        />
      </div>
      <ZIconButton aria-label="刷新密钥、模型和账号" :loading="desk.catalogBusy" :disabled="!!desk.busy" @click="desk.refresh()">
        <RefreshCw :size="16" aria-hidden="true" />
      </ZIconButton>
    </header>

    <div v-if="desk.catalogBusy" class="flex min-h-54 flex-1 items-center justify-center gap-2 text-z-text-secondary" role="status">
      <LoaderCircle :size="18" aria-hidden="true" class="animate-spin motion-reduce:animate-none" />
      正在读取账号与模型…
    </div>
    <div v-else-if="desk.catalogError" class="flex min-h-54 flex-1 flex-col items-center justify-center gap-4 rounded-z-lg bg-z-fill-alter px-4 text-center" role="alert">
      <p>{{ desk.catalogError }}</p>
      <ZButton :icon="RefreshCw" @click="desk.refresh()">
        重新加载
      </ZButton>
    </div>
    <ZEmpty v-else-if="!desk.accounts.length" :icon="Users" title="没有 OpenAI 账号" description="请先在账号管理中添加账号，然后刷新" class="flex-1 content-center" />
    <template v-else>
      <div class="flex min-h-9 flex-wrap items-center justify-between gap-2 rounded-z bg-z-fill-tertiary px-3 py-1 text-z-sm font-emphasis text-z-text-secondary">
        <ZCheckbox
          :model-value="allChecked" :indeterminate="checked > 0 && !allChecked"
          :disabled="submitting || !available.length || (!checked && count >= desk.capacity)"
          :label="bulkLabel"
          @update:model-value="toggle(available, $event && !atLimit)"
        />
        <button
          type="button" class="min-h-7 hover:text-z-primary-text disabled:text-z-text-tertiary"
          :aria-pressed="chosenOnly" :disabled="!count" @click="chosenOnly = !chosenOnly"
        >
          {{ chosenOnly ? '显示全部' : '只看已选' }}
        </button>
      </div>
      <ZEmpty v-if="!visible.length" class="min-h-40 flex-1 content-center" title="没有匹配的账号" description="换个关键词或清除搜索条件" surface="none" size="small" />
      <p v-if="available.length - checked > remaining" class="pt-2 text-z-sm text-z-text-secondary">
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
      <div v-if="visible.length" ref="list" class="account-list cp-scrollbar my-1 overflow-y-auto" role="group" aria-label="账号列表">
        <ZCheckbox
          v-for="a in rows" :key="a.id"
          :model-value="selected.has(a.id)" :aria-label="a.name || a.id"
          :disabled="!!locked(a) || submitting || (!selected.has(a.id) && count >= desk.capacity)"
          class="account-row w-full gap-3 rounded-z px-3"
          :class="{ chosen: selected.has(a.id), locked: !!locked(a) }"
          @update:model-value="toggle([a.id], $event)"
        >
          <template #label>
            <span class="flex min-w-0 items-center gap-2.5">
              <ZAvatar :size="32" shape="square" :class="avatar(a.id)" aria-hidden="true">
                {{ (a.name || a.id).slice(0, 1).toUpperCase() }}
              </ZAvatar>
              <span class="min-w-0 flex-1 leading-snug">
                <span class="block truncate font-bold">{{ a.name || a.id }}</span>
                <span class="block truncate text-z-xs font-medium text-z-text-secondary">{{ a.email && a.email !== a.name ? a.email : `ID · ${a.id.slice(-8)}` }}</span>
              </span>
              <span v-if="locked(a)" class="inline-flex max-w-[44%] items-center gap-1 text-right text-z-xs leading-snug text-z-text-secondary">
                <LockKeyhole v-if="desk.occupied.has(a.id)" :size="13" class="shrink-0" aria-hidden="true" />
                {{ locked(a) }}
              </span>
              <span v-else-if="selected.has(a.id)" class="text-z-sm font-bold text-z-primary-text">第 {{ selected.get(a.id) }} 位</span>
              <span v-else class="inline-flex items-center gap-1.5 text-z-sm text-z-success-text">
                <span class="size-1.5 rounded-full bg-z-success" />可选
              </span>
            </span>
          </template>
        </ZCheckbox>
      </div>
      <div v-if="pages > 1" class="mt-1 flex flex-wrap items-center justify-end gap-2 text-z-sm text-z-text-secondary">
        <span class="mr-auto">共 {{ visible.length }} 个账号</span>
        <ZButton size="small" :disabled="page <= 1" @click="page--">
          上一页
        </ZButton>
        <span class="tabular-nums">{{ page }} / {{ pages }}</span>
        <ZButton size="small" :disabled="page >= pages" @click="page++">
          下一页
        </ZButton>
      </div>
    </template>
    <footer class="mt-auto pt-3">
      <div v-if="confirm" class="flex flex-col gap-2 rounded-z-lg bg-z-primary-container p-3 leading-relaxed text-z-primary-on-container">
        <strong>{{ topics[desk.question].name }} · {{ count }} 个账号，共 {{ desk.estimated }} 次请求</strong>
        <span class="wrap-anywhere">{{ previewNames }}</span>
        <span class="text-z-sm">队列并行数 {{ desk.concurrency }}，按勾选顺序启动。请求会计入所选密钥用量</span>
        <div class="flex justify-end gap-2">
          <ZButton :disabled="submitting" @click="confirm = false">
            返回
          </ZButton>
          <ZButton id="batch-confirm" type="primary" :disabled="!desk.canStart" :loading="submitting" @click="submit">
            确认{{ desk.pending.length ? '加入' : '开始' }} {{ count }} 个
          </ZButton>
        </div>
      </div>
      <div v-else class="flex flex-wrap items-center gap-2">
        <div class="min-w-0 flex-1 leading-relaxed">
          <div class="flex flex-wrap items-center gap-x-2 font-emphasis">
            <span>已选 <b class="text-z-primary-text">{{ count }}</b> 个账号</span>
            <button v-if="count" type="button" class="text-z-sm text-z-primary-text hover:underline" :disabled="submitting" @click="desk.selection = []">
              清空
            </button>
          </div>
          <p class="text-z-sm text-z-text-secondary" role="status">
            <template v-if="count > desk.capacity || !desk.capacity">
              当前还可加入 {{ desk.capacity }} 个账号
            </template>
            <template v-else-if="desk.spec.rp040 && !desk.snapshot?.rp040Ready">
              请先导入 RP040 题图
            </template>
            <template v-else-if="count">
              预计 {{ desk.estimated }} 次请求，计入密钥用量
            </template>
            <template v-else>
              可单选或多选，按勾选顺序启动
            </template>
          </p>
        </div>
        <ZButton :icon="desk.pending.length ? ListPlus : Play" type="primary" :loading="submitting" :disabled="!desk.canStart" @click="submit">
          {{ clickLabel }}
        </ZButton>
      </div>
    </footer>
  </ZCard>
</template>

<style scoped>
.account-list {
  max-height: 304px;
  scrollbar-gutter: stable;
}
.account-row {
  min-height: 50px;
  display: flex;
}
.account-row :deep(> span:last-child) {
  flex: 1;
}
.account-row:not(.locked):hover {
  background: var(--z-color-fill-alter);
}
.account-row.chosen,
.account-row.chosen:hover {
  background: var(--z-color-primary-container);
}
.account-row.locked {
  opacity: 0.8;
}
.avatar-green {
  background: var(--z-color-success-container);
  color: var(--z-color-success-on-container);
}
.avatar-amber {
  background: var(--z-color-warning-container);
  color: var(--z-color-warning-on-container);
}
.avatar-red {
  background: var(--z-color-error-container);
  color: var(--z-color-error-on-container);
}
@media (max-height: 700px) {
  .account-list {
    max-height: 250px;
  }
}
@media (min-width: 880px) and (max-height: 700px) {
  /* 矮屏下保持提交按钮可见，不让右侧队列的高度把它推到屏幕外。 */
  .account-panel {
    align-self: start;
  }
  .account-list {
    max-height: clamp(160px, 100dvh - 24rem, 250px);
  }
  .account-row {
    min-height: 40px;
  }
}
</style>
