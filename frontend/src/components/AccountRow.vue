<script setup lang="ts">
import type { Choice, Job } from '../types'
import { ZAvatar, ZCheckbox } from '@codex-proxy/ui'
import { CircleAlert, Clock3, LoaderCircle } from '@lucide/vue'
import { computed } from 'vue'
import { useDesk } from '../desk'
import { accountSubtitle, questionLabel, resultLabel, statuses, summaryTone } from '../display'
import { accountRestriction } from '../selection'

const props = defineProps<{
  account: Choice
  order?: number
  latest?: Job
  disabled: boolean
}>()
const emit = defineEmits<{ toggle: [checked: boolean, range: boolean] }>()
const desk = useDesk()
const active = computed(() => desk.occupied.get(props.account.id))
const name = computed(() => props.account.name || props.account.id)
const secondary = computed(() => accountSubtitle(props.account))
const restriction = computed(() => accountRestriction(props.account))
const description = computed(() => {
  if (active.value)
    return `${questionLabel(active.value)} · ${statuses[active.value.status]}`
  if (restriction.value)
    return restriction.value.hint
  return props.order
    ? `按勾选顺序第 ${props.order} 位`
    : '可选'
})
const accents = ['blue', 'green', 'amber', 'red']
const accent = computed(() => {
  const n = Array.from(props.account.id).reduce((sum, c) => sum + c.charCodeAt(0), 0)
  return accents[n % accents.length]
})
const tones = {
  danger: 'text-z-error-text',
  warning: 'text-z-warning-text',
  primary: 'text-z-primary-text',
  success: 'text-z-success-text',
  default: 'text-z-text-secondary',
}
// checkbox 的 change 事件不包含 Shift 状态，取同次点击的修饰键。
let extend = false
function rememberShift(event: MouseEvent) {
  extend = event.shiftKey
}
</script>

<template>
  <div class="account-line grid items-center rounded-z" :class="{ chosen: order }">
    <ZCheckbox
      class="account-row" :model-value="!!order" :aria-label="name" :disabled="disabled"
      :aria-description="description"
      @click="rememberShift" @update:model-value="emit('toggle', $event, extend)"
    >
      <template #label>
        <span class="identity flex min-w-0 items-center gap-2.5">
          <ZAvatar :size="32" shape="square" class="avatar" :class="accent" aria-hidden="true">
            {{ name.slice(0, 1).toUpperCase() }}
          </ZAvatar>
          <span class="min-w-0 leading-snug">
            <span class="block truncate font-bold" :title="name">{{ name }}</span>
            <span class="block truncate text-z-xs font-medium text-z-text-secondary" :title="secondary">{{ secondary }}</span>
          </span>
        </span>
        <span
          v-if="active" class="state" :class="active.status === 'queued' ? 'text-z-warning-text' : 'text-z-primary-text'"
          :title="questionLabel(active)"
        >
          <Clock3 v-if="active.status === 'queued'" :size="13" aria-hidden="true" />
          <LoaderCircle v-else class="animate-spin motion-reduce:animate-none" :size="13" aria-hidden="true" />
          {{ statuses[active.status] }}
        </span>
        <span v-else-if="restriction" class="state text-z-text-secondary" :title="restriction.hint">
          <CircleAlert :size="13" aria-hidden="true" class="max-[571px]:hidden" />{{ restriction.label }}
        </span>
        <span v-else class="state text-z-success-text"><span class="size-1.5 rounded-full bg-z-success" />可选</span>
        <span v-if="order" class="sequence rounded-full bg-z-primary font-bold text-z-text-light-solid">{{ order }}</span>
        <span v-else class="sequence text-z-text-tertiary">—</span>
      </template>
    </ZCheckbox>
    <button
      v-if="latest" type="button" class="last-result truncate rounded-z-sm text-left font-bold hover:underline"
      :class="tones[summaryTone(latest)]" :title="`${questionLabel(latest)} · ${resultLabel(latest)}`"
      :aria-label="`查看 ${name} 的最近结果`" aria-haspopup="dialog" @click="desk.openReport(latest)"
    >
      {{ resultLabel(latest) }}
    </button>
    <span v-else class="last-result pointer-events-none text-z-text-secondary">暂无记录</span>
  </div>
</template>

<style scoped>
.account-line {
  grid-template-columns: var(--columns);
  column-gap: var(--column-gap);
  margin-block: 2px;
}
.account-row {
  display: grid;
  grid-template-columns: subgrid;
  grid-column: 1 / -1;
  grid-row: 1;
  min-height: var(--row-height, 54px);
}
.account-row :deep(> span:last-child) {
  display: contents;
}
.account-row :deep(> span:first-of-type) {
  justify-self: end;
}
.account-line:not(.chosen):has(input:enabled):hover {
  background: var(--z-color-fill-alter);
}
.account-line.chosen {
  background: var(--z-color-primary-container);
}
.account-row:has(input:disabled) {
  opacity: 1;
}
.account-row:has(input:disabled) .identity {
  opacity: 0.65;
}
.state {
  display: flex;
  align-items: center;
  gap: 5px;
  white-space: nowrap;
  font-size: var(--z-font-size-sm);
}
.sequence {
  grid-column: -2;
  justify-self: center;
  min-width: 22px;
  padding-inline: 4px;
  text-align: center;
  line-height: 22px;
  font-size: var(--z-font-size-xs);
  font-variant-numeric: tabular-nums;
}
.last-result {
  position: relative;
  grid-area: 1 / 4;
  font-size: var(--z-font-size-sm);
  line-height: 34px;
  min-width: 0;
  justify-self: start;
  max-width: 100%;
}
.green {
  background: var(--z-color-success-container);
  color: var(--z-color-success-on-container);
}
.amber {
  background: var(--z-color-warning-container);
  color: var(--z-color-warning-on-container);
}
.red {
  background: var(--z-color-error-container);
  color: var(--z-color-error-on-container);
}
@media (max-width: 570px) {
  .last-result {
    display: none;
  }
}
@media (max-width: 350px) {
  .avatar {
    display: none;
  }
}
</style>
