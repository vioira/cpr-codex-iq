<script setup lang="ts">
import { ZButton, ZCard, ZEmpty, ZIconButton, ZInput, ZPagination, ZSelect } from '@codex-proxy/ui'
import { ArrowLeft, ChevronRight, RotateCcw, Search, Trash2 } from '@lucide/vue'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { useDesk } from '../desk'
import { amount, efforts, formatTime, jobTime, questionLabel, questions, statuses, topics, totalTokens } from '../display'
import CopyText from './CopyText.vue'
import ResultTag from './ResultTag.vue'

const desk = useDesk()
const stats = useTemplateRef('stats')
const page = ref(1)
const pageSize = ref(10)
const keyword = ref('')
const question = ref('all')
const status = ref('all')
const confirm = ref<number>()
const questionChoices = [
  { label: '全部题目', value: 'all' },
  ...questions.map(id => ({ label: topics[id].name, value: id })),
]
const statusChoices = [
  { label: '全部状态', value: 'all' },
  ...([
    'completed',
    'failed',
    'cancelled',
    'interrupted',
  ] as const).map(id => ({ label: statuses[id], value: id })),
]
const matched = computed(() => {
  const search = keyword.value.trim().toLowerCase()
  return desk.history.filter((job) => {
    const words = [
      job.account.name,
      job.account.id,
      job.spec.model,
      job.observedModel,
      `#${job.batch}`,
    ].join(' ')
    return (question.value === 'all' || job.spec.question === question.value)
      && (status.value === 'all' || job.status === status.value)
      && (!search || words.toLowerCase().includes(search))
  })
})
const visible = computed(() => matched.value.slice((page.value - 1) * pageSize.value, page.value * pageSize.value))
const selectedIds = computed(() => matched.value.map(job => job.id).join(','))
const completed = computed(() => matched.value.filter(j => j.status === 'completed').length)
const failed = computed(() => matched.value.filter(j => j.status === 'failed').length)
const summary = computed(() => JSON.stringify(matched.value.map(job => ({
  账号: job.account.name,
  题目: questionLabel(job),
  请求模型: job.spec.model,
  返回模型: job.observedModel,
  推理强度: job.spec.effort,
  状态: statuses[job.status],
  结果: job.summary,
  耗时: jobTime(job),
  用量: job.tokens,
  时间: formatTime(job.finishedAt, true),
  批次: job.batch,
})), null, 2))
watch([keyword, question, status, pageSize], () => page.value = 1)
watch(() => desk.details, () => confirm.value = undefined)
watch(() => matched.value.length, n => page.value = Math.max(1, Math.min(page.value, Math.ceil(n / pageSize.value))))

function showTop() {
  document.getElementById('app')?.scrollTo({ top: 0 })
}

async function showPage() {
  showTop()
  // 翻到末页时「下一页」会被禁用，让 Tab 从新一页的第一条记录继续。
  await nextTick()
  stats.value?.focus({ preventScroll: true })
}

function requestClear() {
  confirm.value = desk.snapshot?.revision
  showTop()
}

async function clear() {
  if (confirm.value === undefined)
    return
  await desk.clear(confirm.value)
  confirm.value = undefined
}
</script>

<template>
  <section class="grid min-w-0" data-page="history" aria-labelledby="history-title">
    <header class="sticky top-0 z-10 flex flex-wrap items-center gap-2 bg-z-bg-layout pb-3">
      <ZButton :icon="ArrowLeft" size="small" @click="desk.navigate('home')">
        返回测评
      </ZButton>
      <h1 id="history-title" class="section-title mx-1 outline-none" tabindex="-1">
        全部记录
      </h1>
      <span class="mr-auto text-z-sm text-z-text-secondary">保留最近 {{ desk.snapshot?.historyLimit ?? 100 }} 条</span>
      <CopyText :key="selectedIds" :value="matched.length ? summary : ''" label="复制摘要" />
      <ZButton
        type="danger" variant="text" size="small" :icon="Trash2"
        :disabled="!!desk.busy || !desk.history.length || desk.pending.length > 0" @click="requestClear"
      >
        清空记录
      </ZButton>
    </header>
    <ZCard class="grid min-w-0 gap-4" padding="compact">
      <div v-if="confirm !== undefined" role="alert" class="flex flex-wrap items-center gap-3 rounded-z bg-z-error-container p-3 text-z-error-on-container">
        <span class="mr-auto">将清空全部 {{ desk.history.length }} 条记录及原文，包括筛选外的结果。此操作无法撤销</span>
        <ZButton size="small" @click="confirm = undefined">
          取消
        </ZButton>
        <ZButton type="danger" size="small" :loading="desk.busy === 'clear'" @click="clear">
          确认清空
        </ZButton>
      </div>
      <div class="grid min-w-0 grid-cols-2 gap-3 sm:grid-cols-[1fr_10rem_10rem]">
        <ZInput v-model="keyword" :prefix-icon="Search" class="col-span-2 min-w-0 sm:col-span-1" placeholder="搜索账号、模型或批次" clearable aria-label="搜索记录" />
        <ZSelect v-model="question" :options="questionChoices" aria-label="筛选题目" />
        <ZSelect v-model="status" :options="statusChoices" aria-label="筛选状态" />
      </div>
      <p v-if="matched.length" ref="stats" class="history-stats flex flex-wrap gap-x-4 gap-y-1 text-z-sm text-z-text-secondary" role="status" tabindex="-1">
        <span v-if="matched.length > pageSize" class="sr-only">第 {{ page }} 页</span>
        <span>匹配 {{ matched.length }} 条</span>
        <span>已完成 {{ completed }}</span>
        <span v-if="failed" class="text-z-error-text">执行失败 {{ failed }}</span>
        <span class="ml-auto">复制摘要包含本次筛选的所有页</span>
      </p>
      <ZEmpty v-if="!visible.length" title="暂无符合条件的测试记录" description="完成测试后可按题目、模型或账号筛选" />
      <div v-else>
        <div class="history-grid hidden rounded-z bg-z-fill-tertiary py-3 text-z-sm font-bold text-z-text-secondary md:grid">
          <span>账号 / 时间</span>
          <span>题目 / 批次</span>
          <span>模型 / 推理强度</span>
          <span>结果</span>
          <span>耗时 / Token</span>
          <span>操作</span>
        </div>
        <div v-for="job in visible" :key="job.id" class="history-grid grid items-center gap-y-2 rounded-z py-3.5 odd:bg-z-fill-alter/70 hover:bg-z-fill-alter">
          <button class="min-w-0 text-left leading-relaxed hover:text-z-primary-text" type="button" aria-haspopup="dialog" @click="desk.openReport(job, matched)">
            <span class="block truncate font-bold">{{ job.account.name }}</span>
            <span class="block text-z-sm text-z-text-secondary">{{ formatTime(job.finishedAt) }}</span>
          </button>
          <div>
            <span class="block font-emphasis">{{ questionLabel(job) }}</span>
            <span class="text-z-sm text-z-text-secondary">#{{ job.batch }}</span>
          </div>
          <div class="min-w-0">
            <span class="block truncate font-emphasis">{{ job.spec.model }}</span>
            <span class="text-z-sm text-z-text-secondary">{{ efforts[job.spec.effort] }}</span>
          </div>
          <button type="button" class="min-w-0 text-left" :aria-label="`查看 ${job.account.name} 的结果`" aria-haspopup="dialog" @click="desk.openReport(job, matched)">
            <ResultTag :job="job" />
          </button>
          <div class="text-z-sm tabular-nums text-z-text-secondary">
            <span class="block font-emphasis">{{ jobTime(job) }}</span>
            <span>{{ amount(totalTokens(job.tokens)) }} Token</span>
          </div>
          <div class="flex gap-1">
            <ZIconButton size="small" :disabled="desk.occupied.has(job.account.id) || !!desk.busy" :aria-label="`复用 ${job.account.name} 的配置`" @click="desk.configure(job)">
              <RotateCcw :size="15" />
            </ZIconButton>
            <ZIconButton size="small" type="primary" :aria-label="`打开 ${job.account.name} 的详情`" aria-haspopup="dialog" @click="desk.openReport(job, matched)">
              <ChevronRight :size="17" />
            </ZIconButton>
          </div>
        </div>
      </div>
      <ZPagination
        v-model:current-page="page" v-model:page-size="pageSize" :page-sizes="[10, 20, 50]" :total="matched.length"
        @current-change="showPage" @size-change="showPage"
      />
    </ZCard>
  </section>
</template>

<style scoped>
.history-grid {
  grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr) minmax(0, 1.1fr) minmax(0, 1.14fr) minmax(6rem, 0.85fr) 4.5rem;
  column-gap: 12px;
  padding-inline: 12px;
}
@media (max-width: 767px) {
  .history-grid {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
}
@media (max-width: 928px) {
  /* 给宿主默认靠左的悬浮菜单留出空间。 */
  .history-grid,
  .history-stats {
    padding-inline: 32px 4px;
  }
}
</style>
