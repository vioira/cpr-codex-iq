<script setup lang="ts">
import type { Question } from '../types'
import { ZButton } from '@codex-proxy/ui'
import { computed, onMounted, ref } from 'vue'
import { api, errorText } from '../api'
import { useDesk } from '../desk'
import { topics } from '../display'
import PuzzleImage from './PuzzleImage.vue'

const props = defineProps<{ question: Question, rp040: boolean, hideImage?: boolean }>()
const imageKind = computed(() => props.rp040 ? 'rp040' : 'puzzle')
const desk = useDesk()
const error = ref('')
async function load() {
  if (desk.prompts)
    return
  error.value = ''
  try {
    desk.prompts = await api.questions()
  }
  catch (e) {
    error.value = errorText(e)
  }
}
onMounted(load)
</script>

<template>
  <div class="grid gap-3 rounded-z-lg bg-z-fill-alter p-4 leading-relaxed text-z-text-secondary">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
      <strong class="text-z-text">{{ topics[question].name }}{{ question === 'pompeii' ? (rp040 ? ' · RP040 v3' : ' · 花园壁画') : '' }}</strong>
      <span>每个账号 {{ topics[question].calls }} 次模型请求</span>
    </div>
    <template v-if="desk.prompts">
      <p v-for="(text, index) of desk.prompts[question]" :key="index" class="wrap-anywhere">
        <b v-if="question === 'fingerprint'">示例 {{ index + 1 }}&nbsp; </b>{{ text }}
      </p>
    </template>
    <div v-else-if="error" role="alert">
      {{ error }}
      <ZButton variant="link" type="primary" size="small" @click="load">
        重试
      </ZButton>
    </div>
    <div v-else role="status">
      正在读取题目…
    </div>
    <p v-if="question === 'candy'">
      仅核对回答的最终数值，证明过程请自行复核
    </p>
    <p v-else-if="question === 'fingerprint'">
      Dubias 每次随机生成 3 道多语言题目，分别请求 292 至 332 个整数。以上仅为示例，实际题面随报告保存。插件在本地评分，排名不能证明上游身份。
    </p>
    <p v-else-if="question === 'pelican'">
      可从结构、动作协调性与画面表现判断，结果详情提供预览和源码
    </p>
    <template v-else>
      <p>按碎片间的相邻关系计算 F1，满分为 100%{{ rp040 ? '。CD、DF、EI 三对不计入评分' : '' }}</p>
      <PuzzleImage v-if="!hideImage" :key="imageKind" :kind="imageKind" />
    </template>
  </div>
</template>
