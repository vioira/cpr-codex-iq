<script setup lang="ts">
import type { Fingerprint } from '../types'
import { ZProgress } from '@codex-proxy/ui'

defineProps<{ analysis: Fingerprint }>()

function percent(value: number) {
  if (value > 0.9995 && value < 1)
    return '> 99.9%'
  return value > 0 && value < 0.0005
    ? '< 0.1%'
    : `${(value * 100).toFixed(1)}%`
}
</script>

<template>
  <section class="grid gap-3">
    <div class="flex flex-wrap items-baseline gap-2">
      <h3 class="text-base font-bold">
        指纹推测
      </h3>
      <span v-if="analysis.results.length" class="text-lg font-heavy text-z-primary-text">
        {{ analysis.decision === 'partial' ? '初步排名 · ' : '' }}{{ analysis.results[0]?.display_name }}
      </span>
      <span class="text-z-sm text-z-text-secondary">有效采样 {{ analysis.used }}/3 · 各轮整数 {{ analysis.counts.join(' / ') }}</span>
    </div>
    <p v-if="analysis.decision === 'partial'" class="text-z-warning-text">
      未取得三轮有效样本，仅展示初步排名和排名分数，不提供概率。
    </p>
    <p v-else-if="analysis.decision === 'not_model'" class="text-z-warning-text">
      序列变化与参考样本不符，未生成排名。请检查是否存在排序、连续计数或程序生成的数字。
    </p>
    <p v-else-if="analysis.decision === 'unscorable'" class="text-z-warning-text">
      有效样本不足。每轮至少需要 80 个范围内的整数，且达到请求数量的 55%。
    </p>
    <ol class="grid gap-2">
      <li v-for="(row, i) in analysis.results" :key="row.model" class="grid grid-cols-[minmax(7em,1fr)_1fr_5em] items-center gap-2">
        <span class="wrap-anywhere">{{ i + 1 }}. {{ row.display_name }}</span>
        <template v-if="row.probability !== null">
          <ZProgress :percentage="row.probability * 100" :show-text="false" :aria-label="row.display_name" />
          <span class="text-right font-emphasis tabular-nums">{{ percent(row.probability) }}</span>
        </template>
        <span v-else class="col-span-2 text-right tabular-nums">排名分数 {{ row.score.toFixed(3) }}</span>
      </li>
    </ol>
    <p class="text-z-sm leading-relaxed text-z-text-secondary">
      Dubias · 参考库 {{ analysis.builtAt.slice(0, 10) }}。仅列出库内前三名，概率只在库内候选间比较。真实模型可能不在库中，排名不能确认模型身份。
    </p>
  </section>
</template>
