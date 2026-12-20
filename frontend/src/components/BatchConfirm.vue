<script setup lang="ts">
import { ZButton, ZDialog } from '@codex-proxy/ui'
import { computed } from 'vue'
import { useDesk } from '../desk'
import { accountSubtitle, efforts, topics } from '../display'

defineEmits<{ close: [], confirm: [] }>()
const desk = useDesk()
const accounts = computed(() => {
  const byId = new Map(desk.accounts.map(a => [a.id, a]))
  return desk.selection.map(id => byId.get(id)!)
})
const keyName = computed(() => desk.keys.find(k => k.id === desk.clientKeyId)?.name)
const submitting = computed(() => desk.busy === 'submit')
</script>

<template>
  <ZDialog
    title="确认批量测试" width="30rem" :model-value="true" :draggable="false"
    :before-close="() => !submitting" @closed="$emit('close')"
  >
    <div class="grid gap-1 wrap-anywhere max-[492px]:pl-5">
      <p class="font-bold">
        {{ topics[desk.question].name }}{{ desk.spec.rp040 ? ' RP040' : '' }} · {{ accounts.length }} 个账号，预计 {{ desk.estimated }} 次请求
      </p>
      <p class="flex flex-wrap gap-x-3 text-z-sm text-z-text-secondary">
        <span>{{ desk.model }} · {{ efforts[desk.effort] }}</span>
        <span>队列并行数 {{ desk.concurrency }}，按勾选顺序启动</span>
      </p>
      <p class="text-z-sm text-z-text-secondary">
        请求会计入「{{ keyName }}」的密钥用量
      </p>
    </div>
    <ol class="mt-3 divide-y divide-z-border-secondary rounded-z-lg bg-z-fill-alter px-3 max-[492px]:pl-5" aria-label="勾选顺序">
      <li v-for="(a, i) in accounts" :key="a.id" class="flex items-center gap-2 py-2">
        <span class="count shrink-0 tabular-nums">{{ i + 1 }}</span>
        <div class="min-w-0 wrap-anywhere">
          <span class="block font-bold">{{ a.name || a.id }}</span>
          <span class="text-z-xs text-z-text-secondary">{{ accountSubtitle(a) }}</span>
        </div>
      </li>
    </ol>
    <template #footer="{ close }">
      <p v-if="desk.actionError || desk.syncError" role="alert" class="max-h-20 basis-full overflow-y-auto text-z-sm wrap-anywhere text-z-error-text">
        {{ desk.actionError || desk.syncError }}
      </p>
      <ZButton :disabled="submitting" @click="close">
        返回
      </ZButton>
      <ZButton id="batch-confirm" type="primary" :disabled="!desk.canStart" :loading="submitting" @click="$emit('confirm')">
        确认{{ desk.pending.length ? '加入' : '开始' }} {{ accounts.length }} 个
      </ZButton>
    </template>
  </ZDialog>
</template>
