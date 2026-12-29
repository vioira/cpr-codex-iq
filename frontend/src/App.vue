<script setup lang="ts">
import { ZButton, ZConfigProvider, ZDialog } from '@codex-proxy/ui'
import { zhHans } from '@codex-proxy/ui/locale'
import { ArrowUpRight, BookMarked, ChevronDown, History, ListChecks, Radar, SlidersHorizontal } from '@lucide/vue'
import { nextTick, onUnmounted, ref, watch } from 'vue'
import { version } from '../../plugin.json'
import Accounts from './components/Accounts.vue'
import HistoryPage from './components/HistoryPage.vue'
import PatrolPage from './components/PatrolPage.vue'
import QueuePanel from './components/QueuePanel.vue'
import ReportDialog from './components/ReportDialog.vue'
import Settings from './components/Settings.vue'
import Topics from './components/Topics.vue'
import { provideDesk } from './desk'
import { efforts } from './display'

const desk = provideDesk()
const host = window.codexProxyPlugin
const repository = 'https://github.com/vioira/cpr-codex-iq'
const screen = window.matchMedia('(max-width: 879px)')
const compact = ref(screen.matches)
const settingsOpen = ref(false)
const queue = ref<{ jobId?: number }>()
let reportFromQueue = false

function setLayout() {
  compact.value = screen.matches
}
screen.addEventListener('change', setLayout)
onUnmounted(() => screen.removeEventListener('change', setLayout))

watch(() => desk.page, () => queue.value = undefined)
watch(() => desk.details, async (details) => {
  if (details) {
    reportFromQueue = !!queue.value
    queue.value = undefined
  }
  else if (reportFromQueue) {
    // 最近结果所在的队列弹框已关闭，阅读完毕后返回页面上的队列入口。
    reportFromQueue = false
    await nextTick()
    document.getElementById('view-queue')?.focus({ preventScroll: true })
  }
})
watch(() => desk.catalogError, (error) => {
  if (error)
    settingsOpen.value = true
})

async function openRepository(event: MouseEvent) {
  if (!host?.openExternal)
    return
  // 管理台的沙箱只允许通过宿主确认后打开外部链接。
  event.preventDefault()
  try {
    await host.openExternal(repository)
  }
  catch {
    desk.actionError = `无法打开仓库，请复制地址到浏览器访问 ${repository}`
  }
}
</script>

<template>
  <ZConfigProvider :locale="zhHans">
    <main class="grid min-w-0 gap-4 font-sans text-z-text">
      <div v-if="desk.syncError || desk.actionError" class="flex flex-wrap items-center gap-2 rounded-z-lg bg-z-error-container px-3 py-2 text-z-error-on-container" role="alert">
        <span class="mr-auto wrap-anywhere">{{ desk.syncError || desk.actionError }}</span>
        <ZButton v-if="desk.syncError" size="small" @click="desk.sync()">
          重新连接
        </ZButton>
        <ZButton v-else size="small" @click="desk.actionError = ''">
          知道了
        </ZButton>
      </div>
      <section v-show="desk.page === 'home'" class="home grid min-w-0 gap-3" data-page="home" aria-label="账号测评">
        <header class="grid min-w-0 gap-2.5">
          <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-z-sm text-z-text-secondary">
            <a
              v-if="host?.page?.titleHref !== repository"
              :href="repository" target="_blank" rel="noopener noreferrer"
              class="group inline-flex flex-wrap items-center gap-x-3 rounded-z-sm hover:text-z-primary-text"
              aria-label="打开 Codex 账号测评的 GitHub 仓库" @click="openRepository"
            >
              <h1 v-if="!host?.page" class="text-xl font-heavy text-z-text group-hover:text-z-primary-text sm:text-2xl">
                Codex 账号测评
              </h1>
              <span class="inline-flex min-h-7 items-center gap-1.5 rounded-z border border-z-border-secondary bg-z-bg-container px-2 font-emphasis group-hover:border-z-primary">
                <BookMarked :size="15" aria-hidden="true" />
                GitHub<span v-if="host?.page" class="hidden min-[380px]:inline">· vioira/cpr-codex-iq</span>
                <ArrowUpRight :size="15" aria-hidden="true" />
              </span>
            </a>
            <span class="inline-flex items-center gap-1.5">
              当前版本 <b class="rounded-z-sm bg-z-fill-tertiary px-1.5 py-0.5 font-mono tabular-nums">v{{ version }}</b>
            </span>
          </div>
          <div v-if="compact" class="quick-actions grid grid-cols-[1.2fr_1fr_1fr] gap-1.5">
            <ZButton
              id="view-queue" :icon="ListChecks" aria-label="队列与结果" :aria-description="`队列中有 ${desk.pending.length} 个账号`"
              aria-haspopup="dialog" @click="queue = {}"
            >
              队列与结果 <span v-if="desk.pending.length" class="count">{{ desk.pending.length }}</span>
            </ZButton>
            <ZButton id="view-patrol" :icon="Radar" aria-label="自动巡检" @click="desk.navigate('patrol')">
              自动巡检<span v-if="desk.alarms" class="size-1.5 rounded-full bg-z-error" />
            </ZButton>
            <ZButton id="view-history" :icon="History" @click="desk.navigate('history')">
              全部记录
            </ZButton>
          </div>
          <Topics />
        </header>
        <div class="grid min-w-0 gap-2">
          <button
            v-if="compact" type="button" class="flex min-w-0 items-center gap-2 rounded-z-lg bg-z-bg-container px-3 py-3 text-z-sm font-emphasis shadow-z-card"
            :class="{ 'host-settings': host?.page }" aria-controls="settings" :aria-expanded="settingsOpen" aria-label="测试设置" @click="settingsOpen = !settingsOpen"
          >
            <SlidersHorizontal :size="15" class="shrink-0 text-z-text-secondary" aria-hidden="true" />
            <span class="mr-auto truncate">{{ desk.spec.rp040 ? 'RP040 v3 · ' : '' }}{{ desk.model || '选择模型' }} · {{ efforts[desk.effort] }} · {{ desk.concurrency }} 路并行</span>
            <span class="shrink-0 text-z-primary-text">{{ settingsOpen ? '收起' : '设置' }}</span>
            <ChevronDown :size="15" class="shrink-0 text-z-primary-text" :class="{ 'rotate-180': settingsOpen }" aria-hidden="true" />
          </button>
          <Settings v-show="!compact || settingsOpen" id="settings" />
        </div>
        <Accounts :compact="compact" @show-queue="queue = { jobId: $event }" />
      </section>
      <KeepAlive>
        <HistoryPage v-if="desk.page === 'history'" />
        <PatrolPage v-else-if="desk.page === 'patrol'" />
      </KeepAlive>
    </main>
    <ZDialog v-if="queue" title="队列与结果" width="30rem" :model-value="true" :draggable="false" @closed="queue = undefined">
      <QueuePanel :job-id="queue.jobId" />
    </ZDialog>
    <ReportDialog v-if="desk.details" v-bind="desk.details" />
  </ZConfigProvider>
</template>

<style scoped>
.quick-actions :deep(button) {
  white-space: nowrap;
  gap: 6px;
  padding-inline: 6px;
  font-size: 13px;
}
/* 窄屏管理台的悬浮侧栏按钮默认停靠在左侧。 */
.host-settings {
  padding-left: 48px;
}
@media (max-width: 400px) {
  .host-settings > svg:first-child,
  .quick-actions :deep(button > span:first-child:has(svg)) {
    display: none;
  }
}
</style>
