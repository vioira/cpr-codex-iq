<script setup lang="ts">
import type { AccountFilter } from '../selection'
import { ZButton, ZCard, ZCheckbox, ZEmpty, ZIconButton, ZInput } from '@codex-proxy/ui'
import { ListPlus, LoaderCircle, Play, RefreshCw, Search, Users } from '@lucide/vue'
import { computed, nextTick, ref, toRef, useTemplateRef, watch } from 'vue'
import { useDesk } from '../desk'
import { accountGroups, latestByAccount, permitted, selectionRange, toggleSelection } from '../selection'
import AccountRow from './AccountRow.vue'
import BatchConfirm from './BatchConfirm.vue'

const emit = defineEmits<{ submitted: [] }>()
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
const count = computed(() => desk.selection.length)
const selected = computed(() => new Map(desk.selection.map((id, i) => [id, i + 1])))
const latest = computed(() => latestByAccount(desk.history))
const groups = computed(() => accountGroups(desk.accounts, search.value, desk.occupied, selected.value))
const visible = computed(() => groups.value[filter.value])
const available = computed(() => visible.value.filter(a => permitted(a, desk.occupied)).map(a => a.id))
const rows = computed(() => visible.value.slice((page.value - 1) * pageSize, page.value * pageSize))
const pages = computed(() => Math.ceil(visible.value.length / pageSize))
const remaining = computed(() => Math.max(0, desk.capacity - count.value))
const checked = computed(() => available.value.filter(id => selected.value.has(id)).length)
const allChecked = computed(() => checked.value > 0 && checked.value === available.value.length)
const atLimit = computed(() => !remaining.value && checked.value > 0 && !allChecked.value)
const bulkLabel = computed(() => atLimit.value || allChecked.value
  ? `取消勾选 (${checked.value})`
  : `${search.value ? '全选匹配' : '全选可用'} (${Math.min(available.value.length, checked.value + remaining.value)})`)
const clickLabel = computed(() => desk.pending.length
  ? '加入队列'
  : count.value > 1
    ? '批量测试'
    : '开始测试')
const submitting = computed(() => desk.busy === 'submit')
let anchor: string | undefined

watch([
  search,
  filter,
  () => desk.accounts,
], () => {
  page.value = 1
  anchor = undefined
  list.value?.scrollTo({ top: 0 })
})
watch(pages, n => page.value = Math.max(1, Math.min(page.value, n)))
watch(page, () => list.value?.scrollTo({ top: 0 }))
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
  page.value = next
  await nextTick()
  // 窄屏上整页滚动，翻页后从新的一页首行开始，保留 Shift 连选的起点。
  list.value?.scrollIntoView({ block: 'start' })
  list.value?.focus({ preventScroll: true })
}

async function submit() {
  if (!desk.canStart)
    return
  if (count.value > 1 && !confirm.value) {
    confirm.value = true
    return
  }
  if (await desk.start()) {
    resetFilters()
    emit('submitted')
  }
}
</script>

<template>
  <ZCard class="account-panel flex min-h-0 min-w-0 flex-col" padding="compact" aria-labelledby="account-title">
    <header class="flex items-center gap-2">
      <span class="hidden size-7 shrink-0 items-center justify-center rounded-z bg-z-primary-container text-z-primary-on-container max-[880px]:inline-flex">
        <Users :size="16" aria-hidden="true" />
      </span>
      <h2 id="account-title" tabindex="-1" class="section-title shrink-0 outline-none">
        选择账号
      </h2>
      <span v-if="desk.accounts.length" class="total rounded-z bg-z-fill-tertiary px-1.5 py-0.5 text-z-xs font-bold tabular-nums text-z-text-secondary">{{ desk.accounts.length }}</span>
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
      <div class="filters my-2.5 flex flex-wrap items-center gap-1 text-z-sm text-z-text-secondary" role="group" aria-label="筛选账号">
        <button
          v-for="(label, key) in filters" :key="key" type="button" :aria-pressed="filter === key"
          class="inline-flex min-h-8 items-center gap-1.5 rounded-z px-2.5 font-emphasis hover:bg-z-fill-tertiary" @click="filter = key"
        >
          {{ label }} <span class="text-z-xs tabular-nums">{{ groups[key].length }}</span>
        </button>
        <span class="ml-auto hidden text-z-xs min-[640px]:inline">
          <kbd class="mr-1 rounded-z-sm border border-z-border-secondary px-1.5 py-0.5 font-sans">Shift</kbd> 连选账号
        </span>
      </div>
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
        <div class="account-columns sticky top-0 z-10 mb-1 grid min-h-8 items-center rounded-z bg-z-bg-layout text-z-sm font-emphasis text-z-text-secondary">
          <ZCheckbox
            class="bulk" :model-value="allChecked" :indeterminate="checked > 0 && !allChecked"
            :disabled="submitting || !available.length || (!checked && !remaining)"
            :aria-label="bulkLabel" @update:model-value="toggle(available, $event && !atLimit)"
          >
            <template #label>
              <span :title="bulkLabel">账号</span>
            </template>
          </ZCheckbox>
          <span>状态</span>
          <span class="max-[571px]:hidden">最近结果</span>
          <span class="justify-self-center">顺序</span>
        </div>
        <div v-if="!visible.length" class="grid justify-items-center gap-1 py-4 text-z-sm text-z-text-secondary">
          <span>{{ filter === 'occupied' && !search ? '当前没有占用中的账号' : '没有符合条件的账号' }}</span>
          <ZButton variant="link" type="primary" size="small" @click="resetFilters">
            显示全部账号
          </ZButton>
        </div>
        <AccountRow
          v-for="a in rows" :key="a.id" :account="a" :order="selected.get(a.id)" :latest="latest.get(a.id)"
          :disabled="submitting || !permitted(a, desk.occupied) || (!selected.has(a.id) && !remaining)"
          @toggle="(value, range) => toggleRow(a.id, value, range)"
        />
      </div>
      <div v-if="pages > 1" class="mt-1 flex flex-wrap items-center justify-end gap-2 text-z-sm text-z-text-secondary">
        <span class="mr-auto">共 {{ visible.length }} 个账号</span>
        <ZButton size="small" :disabled="page <= 1" @click="changePage(page - 1)">
          上一页
        </ZButton>
        <span class="tabular-nums">{{ page }} / {{ pages }}</span>
        <ZButton size="small" :disabled="page >= pages" @click="changePage(page + 1)">
          下一页
        </ZButton>
      </div>
    </template>
    <footer class="mt-2 flex flex-wrap items-center gap-2 border-t border-z-border-secondary pt-3">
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
            预计 {{ desk.estimated }} 次请求<span class="hidden min-[540px]:inline"> · {{ count === 1 ? '计入密钥用量' : '按勾选顺序启动' }}</span>
          </template>
          <template v-else>
            可单选或多选<span class="hidden min-[540px]:inline">，按勾选顺序启动</span>
          </template>
        </p>
      </div>
      <ZButton :icon="desk.pending.length ? ListPlus : Play" type="primary" :loading="submitting" :disabled="!desk.canStart" @click="submit">
        {{ clickLabel }}
      </ZButton>
    </footer>
  </ZCard>
  <BatchConfirm v-if="confirm" @close="confirm = false" @confirm="submit" />
</template>

<style scoped>
.filters button[aria-pressed='true'] {
  background: var(--z-color-primary-container);
  color: var(--z-color-primary-text);
  font-weight: 700;
}
.account-list {
  --columns: 28px minmax(0, 1fr) max(64px, 15%) 25% 52px;
  --column-gap: 10px;
  scroll-padding-top: 36px;
}
.account-columns {
  grid-template-columns: var(--columns);
  column-gap: var(--column-gap);
}
.bulk {
  display: grid;
  grid-column: 1 / 3;
  grid-template-columns: subgrid;
  align-self: stretch;
  font-size: inherit;
  color: inherit;
}
.bulk :deep(> span:first-of-type) {
  justify-self: end;
}
@media (min-width: 880px) and (max-height: 700px) {
  .account-list {
    --row-height: 46px;
  }
  .filters {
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
  .account-list {
    --columns: 24px minmax(0, 1fr) 54px 40px;
    --column-gap: 8px;
    --row-height: 58px;
  }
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
  .total {
    display: none;
  }
  .filters {
    gap: 0;
  }
  .filters button {
    padding-inline: 5px;
  }
  .account-list {
    --columns: 20px minmax(0, 1fr) 54px 34px;
    --column-gap: 6px;
  }
}
</style>
