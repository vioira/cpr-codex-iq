<script setup lang="ts">
import type { Recent } from '../types'
import { ZPopover } from '@codex-proxy/ui'
import { useDesk } from '../desk'
import { effortLabel, formatTime, jobTime, keyLabel, topics } from '../display'
import ResultTag from './ResultTag.vue'

defineProps<{ job: Recent, label: string }>()
const emit = defineEmits<{ select: [job: Recent] }>()
const desk = useDesk()
</script>

<template>
  <ZPopover role="tooltip" trigger="hover" placement="top" :show-after="300" :hide-after="50">
    <template #reference="{ id, open, close }">
      <button
        type="button" class="grid size-full min-w-0 grid-cols-1 place-items-center rounded-z-sm text-left"
        :aria-label="label" :aria-describedby="open ? id : undefined" aria-haspopup="dialog"
        @click="close(); emit('select', job)"
      >
        <slot />
      </button>
    </template>
    <div class="max-w-[min(21rem,calc(100vw-2rem))] px-3 py-2.5 text-z-sm">
      <div class="mb-2 flex items-center justify-between gap-3">
        <strong class="shrink-0">{{ topics[job.spec.question].name }}</strong>
        <ResultTag :job="job" />
      </div>
      <dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1 tabular-nums">
        <dt class="text-z-text-secondary">
          测试模型
        </dt>
        <dd class="wrap-anywhere font-emphasis">
          {{ job.spec.model }}
        </dd>
        <dt class="text-z-text-secondary">
          推理强度
        </dt>
        <dd>{{ effortLabel(job.spec.effort) }}</dd>
        <template v-if="job.spec.question === 'pompeii'">
          <dt class="text-z-text-secondary">
            题图
          </dt>
          <dd>{{ job.spec.rp040 ? 'RP040 v3' : '花园壁画' }}</dd>
        </template>
        <dt class="text-z-text-secondary">
          API 密钥
        </dt>
        <dd class="wrap-anywhere">
          {{ keyLabel(desk.keys, job.spec.clientKeyId) }}
        </dd>
        <dt class="text-z-text-secondary">
          完成时间
        </dt>
        <dd>{{ formatTime(job.finishedAt, true) }}</dd>
        <dt class="text-z-text-secondary">
          测试耗时
        </dt>
        <dd>{{ jobTime(job) }}</dd>
      </dl>
    </div>
  </ZPopover>
</template>
