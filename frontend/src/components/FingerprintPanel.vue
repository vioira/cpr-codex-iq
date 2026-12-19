<script setup lang="ts">
import type { Analysis } from '../fingerprint'
import type { Report } from '../types'
import { ZButton, ZProgress } from '@codex-proxy/ui'
import { computed, onMounted, shallowRef } from 'vue'
import { errorText } from '../api'
import { analyze } from '../fingerprint'

const props = defineProps<{ report: Report }>()
const analysis = shallowRef<Analysis>()
const error = shallowRef('')
const result = computed(() => analysis.value?.result)
const bars = computed(() => {
  if (!result.value)
    return []
  return [
    ...result.value.results.slice(0, 3).map(r => ({ name: r.display_name, p: r.probability, unknown: false })),
    { name: '参考库以外', p: result.value.unknown_probability, unknown: true },
  ]
})
function percent(value: number) {
  return value > 0 && value < 0.0005
    ? '< 0.1%'
    : `${(value * 100).toFixed(1)}%`
}
async function run() {
  error.value = ''
  try {
    analysis.value = await analyze(props.report.id, props.report)
  }
  catch (e) {
    error.value = errorText(e)
  }
}
onMounted(run)
</script>

<template>
  <section class="grid gap-3">
    <div v-if="analysis" class="flex flex-wrap items-baseline gap-2">
      <h3 class="text-base font-bold">
        指纹推测
      </h3>
      <span class="text-lg font-heavy text-z-primary-text">{{ analysis.label }}</span>
      <span class="text-z-sm text-z-text-secondary">三轮有效数字 {{ analysis.counts.join(' / ') }}</span>
    </div>
    <div v-if="result" class="grid gap-2.5">
      <div v-for="row in bars" :key="row.name" class="grid grid-cols-[minmax(7em,0.75fr)_1fr_4.7em] items-center gap-2">
        <span class="wrap-anywhere">{{ row.name }}</span>
        <ZProgress :percentage="row.p * 100" :show-text="false" :status="row.unknown ? 'warning' : ''" :aria-label="row.name" />
        <span class="text-right font-emphasis tabular-nums">{{ percent(row.p) }}</span>
      </div>
      <p v-if="!result.accepted_model" class="text-z-warning-text">
        {{ result.reject_reason_zh || '候选模型没有达到可靠归因阈值' }}
      </p>
    </div>
    <p v-else-if="analysis" class="text-z-warning-text">
      有回答未达到采样要求，请检查三轮输出是否完整。此次不做模型归因
    </p>
    <div v-else-if="error" role="alert">
      {{ error }}
      <ZButton variant="link" type="primary" @click="run">
        重新分析
      </ZButton>
    </div>
    <p v-else role="status">
      正在使用本地参考库分析…
    </p>
    <p class="text-z-sm leading-relaxed text-z-text-secondary">
      ModelTrace 根据整数选择分布估算相似模型，列出前三名及库外概率。采样策略、模型版本和参考库覆盖均会影响结果，无法据此确认实际模型
    </p>
  </section>
</template>
