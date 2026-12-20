<script setup lang="ts">
import { ZButton, ZConfigProvider } from '@codex-proxy/ui'
import { zhHans } from '@codex-proxy/ui/locale'
import Accounts from './components/Accounts.vue'
import HistoryDialog from './components/HistoryDialog.vue'
import QueuePanel from './components/QueuePanel.vue'
import ReportDialog from './components/ReportDialog.vue'
import Settings from './components/Settings.vue'
import Topics from './components/Topics.vue'
import { provideDesk } from './desk'

const desk = provideDesk()
</script>

<template>
  <ZConfigProvider :locale="zhHans">
    <main class="grid min-w-0 gap-4 font-sans text-z-text">
      <div v-if="desk.syncError || desk.actionError" class="flex flex-wrap items-center gap-2 rounded-z-lg bg-z-error-container px-3 py-2 text-z-error-on-container" role="alert">
        <span class="mr-auto">{{ desk.syncError || desk.actionError }}</span>
        <ZButton v-if="desk.syncError" size="small" @click="desk.refresh()">
          重新连接
        </ZButton>
        <ZButton v-else size="small" @click="desk.actionError = ''">
          知道了
        </ZButton>
      </div>
      <Topics />
      <Settings />
      <div class="work-grid">
        <Accounts />
        <QueuePanel />
      </div>
    </main>
    <HistoryDialog v-if="desk.historyOpen" />
    <ReportDialog v-if="desk.details" v-bind="desk.details" />
  </ZConfigProvider>
</template>
