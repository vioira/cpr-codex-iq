<script setup lang="ts">
import { ZButton, ZCard, ZSegmented, ZSelect } from '@codex-proxy/ui'
import { BookOpen, ChevronUp, Upload } from '@lucide/vue'
import { computed, useTemplateRef } from 'vue'
import { useDesk } from '../desk'
import { effortOptions } from '../display'
import Prompts from './Prompts.vue'

const desk = useDesk()
const upload = useTemplateRef<HTMLInputElement>('upload')
const keyOptions = computed(() => desk.keys.map(k => ({
  label: k.enabled
    ? k.name
    : `${k.name}（已停用）`,
  value: k.id,
  disabled: !k.enabled,
  description: desk.keys.length > 1
    ? `ID · ${k.id.slice(-8)}`
    : '',
})))
const models = computed(() => desk.models.map(value => ({ label: value, value })))
const parallelOptions = computed(() => Array.from({ length: desk.snapshot?.maxConcurrency ?? 5 }, (_, index) => ({
  label: String(index + 1),
  value: String(index + 1),
})))
const disabled = computed(() => !!desk.busy || desk.catalogBusy)
const puzzleOptions = computed(() => [
  { label: '花园壁画', value: 'garden' },
  { label: 'RP040 v3', value: 'rp040' },
])
async function onFile() {
  const file = upload.value?.files?.item(0)
  if (!file)
    return
  await desk.importImage(file)
  if (upload.value)
    upload.value.value = ''
}
</script>

<template>
  <ZCard padding="compact" class="grid min-w-0 gap-3 py-3" aria-label="测试设置">
    <div class="settings">
      <div class="control">
        <span id="key-label">API 密钥</span>
        <ZSelect
          :model-value="desk.clientKeyId || undefined" :options="keyOptions"
          aria-labelledby="key-label" placeholder="选择执行密钥" :filterable="keyOptions.length > 6"
          :disabled="disabled || !keyOptions.length" @update:model-value="desk.selectKey"
        />
      </div>
      <div class="control">
        <span id="model-label">模型</span>
        <ZSelect
          :model-value="desk.model || undefined" :options="models" aria-labelledby="model-label"
          :placeholder="desk.catalogBusy ? '读取模型中…' : '请选择模型'" filterable
          :disabled="disabled || !models.length" @update:model-value="desk.selectModel"
        />
      </div>
      <div class="control">
        <span id="effort-label">推理强度</span>
        <ZSelect v-model="desk.effort" :options="effortOptions" aria-labelledby="effort-label" :disabled="!!desk.busy" />
      </div>
      <div class="control">
        <span id="concurrency-label" title="对所有批次即时生效，调低并行数不会中断已启动的测试">队列并行数</span>
        <ZSegmented
          aria-labelledby="concurrency-label" :options="parallelOptions" :model-value="String(desk.concurrency)"
          :disabled="!desk.snapshot || !!desk.busy || !!desk.syncError"
          @update:model-value="desk.control({ action: 'setConcurrency', concurrency: Number($event) })"
        />
      </div>
      <ZButton
        :icon="desk.showPrompts ? ChevronUp : BookOpen" :aria-expanded="desk.showPrompts"
        @click="desk.showPrompts = !desk.showPrompts"
      >
        {{ desk.showPrompts ? '收起题目' : '查看题目' }}
      </ZButton>
    </div>
    <div v-if="desk.question === 'pompeii'" class="flex flex-wrap items-center gap-3">
      <span id="variant-label" class="font-emphasis">题图</span>
      <ZSelect
        class="w-38" :model-value="desk.rp040 ? 'rp040' : 'garden'"
        :options="puzzleOptions" aria-labelledby="variant-label"
        :disabled="!!desk.busy" @update:model-value="desk.rp040 = $event === 'rp040'"
      />
      <template v-if="desk.rp040 && !desk.snapshot?.rp040Ready">
        <input ref="upload" type="file" accept=".png,image/png" hidden aria-label="选择 RP040 题图" @change="onFile">
        <ZButton :icon="Upload" :loading="desk.busy === 'upload'" @click="upload?.click()">
          导入 question.png
        </ZButton>
        <p class="basis-full text-z-sm text-z-text-secondary">
          仅使用你有权交给所选上游处理的 RP040 v3 题图。题图只存于插件进程内存，重启后需重新导入
        </p>
      </template>
      <span v-else class="text-z-sm text-z-text-secondary">{{ desk.rp040 ? '题图已校验 · ' : '' }}该题需要支持图像输入的模型</span>
    </div>
    <Prompts v-if="desk.showPrompts" :question="desk.question" :rp040="desk.spec.rp040" />
  </ZCard>
</template>

<style scoped>
.settings {
  display: grid;
  grid-template-columns: 1fr 1.18fr 0.94fr minmax(11rem, 0.9fr) auto;
  gap: 16px;
  align-items: end;
}

.control {
  display: grid;
  gap: 6px;
  min-width: 0;
}

.control > span {
  font-size: var(--z-font-size-sm);
  font-weight: 650;
  line-height: 1.4;
}

.control :deep([role='radio'][aria-checked='true']) {
  color: var(--z-color-primary-on-container);
  font-weight: 750;
}

@media (max-width: 879px) {
  .settings {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .settings > :last-child {
    grid-column: 1 / -1;
  }
}

@media (max-width: 500px) {
  .settings {
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
  }
  /* 宿主移动端默认在左侧显示悬浮菜单，给标签留出操作空间。 */
  .control {
    grid-template-columns: 94px minmax(0, 1fr);
    align-items: center;
    gap: 12px;
  }
  .control > span {
    text-align: right;
  }
  .control :deep([role='radio']) {
    padding-inline: 0.25rem;
  }
}
</style>
