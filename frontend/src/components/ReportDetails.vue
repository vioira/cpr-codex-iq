<script setup lang="ts">
import type { Job, Report } from '../types'
import { ZButton, ZSegmented } from '@codex-proxy/ui'
import { BookOpen } from '@lucide/vue'
import { computed, onMounted, ref, shallowRef } from 'vue'
import { api, errorText } from '../api'
import { useDesk } from '../desk'
import { amount, duration, efforts, formatTime, jobTime, totalTokens } from '../display'
import Artwork from './Artwork.vue'
import CopyText from './CopyText.vue'
import FingerprintPanel from './FingerprintPanel.vue'
import Prompts from './Prompts.vue'
import PuzzleImage from './PuzzleImage.vue'

const props = defineProps<{ job: Job }>()
const desk = useDesk()
const report = shallowRef<Report>()
const round = ref('0')
const error = ref('')
const rescoring = ref(false)
const rescoreError = ref('')
const showPrompt = ref(false)
const sample = computed(() => report.value?.samples[Number(round.value)])
const recovered = computed(() => report.value?.samples.flatMap((item, i) => item.recovered
  ? [i + 1]
  : []) ?? [])
const rounds = computed(() => report.value?.samples.map((_, i) => ({
  value: String(i),
  label: `第 ${i + 1} 轮`,
})) ?? [])
const verdict = computed(() => report.value?.verdict)
const metrics = computed(() => [
  [
    '测试耗时',
    jobTime(props.job),
  ],
  [
    '输入 Token',
    amount(props.job.tokens.input),
  ],
  [
    '输出 Token',
    amount(props.job.tokens.output),
  ],
  [
    '其中推理',
    amount(props.job.tokens.reasoning),
  ],
  [
    '总 Token',
    amount(totalTokens(props.job.tokens)),
  ],
])
async function load() {
  error.value = ''
  if (props.job.slot === null)
    return
  try {
    report.value = await api.report(props.job.id)
  }
  catch (e) {
    error.value = errorText(e)
  }
}
onMounted(load)

async function rescore() {
  if (rescoring.value)
    return
  rescoring.value = true
  rescoreError.value = ''
  try {
    await api.rescore(props.job.id)
  }
  catch (e) {
    rescoreError.value = errorText(e)
  }
  finally {
    await desk.sync()
    rescoring.value = false
  }
}
</script>

<template>
  <div class="grid min-w-0 grid-cols-1 gap-4 text-z-text">
    <section class="grid min-w-0 grid-cols-1 gap-3">
      <div class="flex flex-wrap gap-x-5 gap-y-1 text-z-sm wrap-anywhere text-z-text-secondary">
        <span class="wrap-anywhere">请求模型 <b class="text-z-text">{{ job.spec.model }}</b></span>
        <span class="wrap-anywhere">返回模型 <b class="text-z-text">{{ job.observedModel || '—' }}</b></span>
        <span>推理强度 <b class="text-z-text">{{ efforts[job.spec.effort] }}</b></span>
        <span>密钥 <b class="text-z-text">{{ desk.keys.find(k => k.id === job.spec.clientKeyId)?.name ?? `ID · ${job.spec.clientKeyId.slice(-8)}` }}</b></span>
        <span class="sm:ml-auto tabular-nums">{{ formatTime(job.finishedAt, true) }} · 批次 #{{ job.batch }}</span>
      </div>
      <dl class="grid grid-cols-2 gap-3 rounded-z-lg bg-z-fill-alter px-4 py-3 wrap-anywhere min-[370px]:grid-cols-3 sm:grid-cols-5 sm:p-4">
        <div v-for="[label, value] in metrics" :key="label">
          <dt class="text-z-sm font-emphasis text-z-text-secondary">
            {{ label }}
          </dt>
          <dd class="mt-1 text-base font-heavy tabular-nums">
            {{ value }}
          </dd>
        </div>
      </dl>
      <div v-if="report?.canRescore" class="flex flex-wrap items-center justify-between gap-2 rounded-z bg-z-warning-container p-3 text-z-warning-on-container">
        <p class="min-w-48 flex-1">
          第 3 轮响应流校验异常，但已保存足量整数。可用三轮原文更新评分，无需再次请求模型。
        </p>
        <ZButton size="small" :loading="rescoring" @click="rescore">
          用原文重新评分
        </ZButton>
        <p v-if="rescoreError" class="basis-full" role="alert">
          {{ rescoreError }}
        </p>
      </div>
      <p v-else-if="job.status !== 'completed' || job.slot === null" class="rounded-z bg-z-warning-container p-3 text-z-warning-on-container">
        {{ job.summary }}
      </p>
      <p v-if="report?.fingerprint && recovered.length" class="rounded-z bg-z-warning-container p-3 text-z-warning-on-container">
        第 {{ recovered.join('、') }} 轮返回正文后出现流校验错误。已使用收到的回答评分，未重发请求。用量以宿主记录为准。
      </p>
      <button v-if="job.spec.question !== 'fingerprint' || report?.samples.length" type="button" class="inline-flex w-fit items-center gap-2 font-emphasis text-z-primary-text" :aria-expanded="showPrompt" @click="showPrompt = !showPrompt">
        <BookOpen :size="16" aria-hidden="true" />{{ showPrompt ? '收起题目' : '查看题目' }}
      </button>
      <div v-if="showPrompt && job.spec.question === 'fingerprint'" class="grid gap-3 rounded-z-lg bg-z-fill-alter p-4">
        <p v-for="(item, i) in report?.samples" :key="i" class="wrap-anywhere">
          <b>第 {{ i + 1 }} 轮 · {{ item.expectedCount }} 个整数</b> {{ item.prompt || '旧版记录未保存题面' }}
        </p>
      </div>
      <Prompts v-else-if="showPrompt" :question="job.spec.question" :rp040="job.spec.rp040" :hide-image="verdict?.kind === 'pompeii'" />
    </section>
    <div v-if="error" role="alert" class="rounded-z bg-z-error-container p-3 text-z-error-on-container">
      {{ error }}
      <ZButton variant="link" type="primary" @click="load">
        重新读取
      </ZButton>
    </div>
    <div v-else-if="job.slot !== null && !report" role="status">
      正在读取报告…
    </div>
    <div v-if="report?.fingerprint" class="border-t border-z-split pt-4">
      <FingerprintPanel :analysis="report.fingerprint" />
    </div>
    <div v-else-if="verdict && report" class="border-t border-z-split pt-4">
      <div v-if="verdict.kind === 'candy'" class="grid gap-2 leading-relaxed">
        <h3 class="text-base font-bold">
          回答 {{ verdict.answer }} 颗 · 参考答案 21 颗
        </h3>
        <p>圆形的西瓜味只有 8 颗，取 9 颗必有苹果味或桃子味。五角星形中，去掉苹果味还剩 10 颗，去掉桃子味还剩 11 颗。取 12 颗必有这两种口味，因此可以跨形状配对。</p>
        <p class="text-z-text-secondary">
          若总数不超过 20 颗，圆形取 8 颗及以下时可能全是西瓜味。圆形取 9 至 15 颗时，五角星形最多取 11 颗，两种形状都可能没有桃子味。圆形取 16 颗及以上时，五角星形最多取 4 颗，可能全是西瓜味。自动评分只核对最终数值。
        </p>
      </div>
      <Artwork v-else-if="verdict.kind === 'pelican' && sample" :text="sample.text" />
      <p v-else-if="verdict.kind === 'fingerprint'">
        未保存 Dubias 评分，可查看原始采样或重新测试。
      </p>
      <div v-else-if="verdict.kind === 'pompeii'" class="grid gap-3">
        <h3 class="text-base font-bold">
          {{ job.spec.rp040 ? 'RP040 v3' : '花园壁画' }} · F1 {{ verdict.score.toFixed(2) }}%
        </h3>
        <div class="grid gap-2 rounded-z-lg bg-z-fill-alter p-3 text-z-sm leading-relaxed">
          <p><b class="text-z-success-text">正确 {{ verdict.correct.length }} 对</b>&nbsp; {{ verdict.correct.join(' · ') || '—' }}</p>
          <p><b class="text-z-error-text">误判 {{ verdict.extra.length }} 对</b>&nbsp; {{ verdict.extra.join(' · ') || '—' }}</p>
          <p><b class="text-z-warning-text">漏判 {{ verdict.missing.length }} 对</b>&nbsp; {{ verdict.missing.join(' · ') || '—' }}</p>
          <p v-if="verdict.ignored.length">
            已排除&nbsp; {{ verdict.ignored.join(' · ') }}
          </p>
        </div>
        <p class="text-z-sm text-z-text-secondary">
          F1 = 2 × 正确数 ÷（预测数 + 标准数）{{ job.spec.rp040 ? '，不计 CD、DF、EI 三对' : '' }}
        </p>
        <PuzzleImage v-if="job.spec.rp040" kind="rp040" />
        <div v-else class="grid gap-4 md:grid-cols-2">
          <PuzzleImage kind="puzzle" />
          <PuzzleImage kind="solution" />
        </div>
      </div>
      <p v-else-if="verdict.kind === 'review'" class="text-z-warning-text">
        {{ verdict.reason }}
      </p>
    </div>
    <section v-if="sample" class="grid min-w-0 grid-cols-1 gap-3 border-t border-z-split pt-4">
      <div class="flex flex-wrap items-center gap-3">
        <h3 class="mr-auto text-base font-bold">
          {{ job.spec.question === 'pelican' ? 'SVG 源码' : '原始回答' }}
        </h3>
        <ZSegmented v-if="rounds.length > 1" v-model="round" size="small" aria-label="采样轮次" :options="rounds" />
        <CopyText :value="sample.text" label="复制回答" />
      </div>
      <p v-if="sample.truncated" class="text-z-warning-text">
        正文超出保存上限，仅保留前段。评分最多使用本轮请求数量的整数。
      </p>
      <pre class="cp-scrollbar max-h-96 overflow-auto rounded-z-lg bg-z-fill-alter p-4 font-mono leading-relaxed wrap-anywhere whitespace-pre-wrap">{{ sample.text || '本次没有收到正文' }}</pre>
      <div class="flex flex-wrap gap-x-4 gap-y-1 text-z-sm text-z-text-secondary">
        <span>首段文字 {{ duration(sample.firstTextMs) }}</span>
        <span>本轮耗时 {{ duration(sample.elapsedMs) }}</span>
        <span>本轮 Token {{ amount(totalTokens(sample.tokens)) }}</span>
        <span class="wrap-anywhere">请求 ID {{ sample.requestId }}</span>
      </div>
    </section>
  </div>
</template>
