<script setup lang="ts">
import { Check } from '@lucide/vue'
import { useDesk } from '../desk'
import { questions, topics } from '../display'

const desk = useDesk()
</script>

<template>
  <section class="grid grid-cols-2 gap-3 md:grid-cols-4 md:gap-4" aria-label="选择题目">
    <button
      v-for="q in questions"
      :key="q"
      type="button"
      class="topic flex min-w-0 items-center justify-between gap-1.5 rounded-z-card p-3.5 text-left shadow-z-card sm:gap-3 sm:p-4"
      :aria-pressed="desk.question === q"
      :disabled="desk.busy === 'submit'"
      @click="desk.question = q"
    >
      <span class="min-w-0">
        <span class="flex items-center gap-2 text-base leading-tight font-heavy">
          {{ topics[q].name }}
          <Check v-if="desk.question === q" :size="16" :stroke-width="3" class="text-z-primary-text" aria-hidden="true" />
        </span>
        <span class="mt-2 block text-z-sm leading-snug font-emphasis text-z-text-secondary">{{ topics[q].desc }}</span>
      </span>
      <span class="flex size-9 shrink-0 items-center justify-center rounded-z-lg" :class="topics[q].tone">
        <component :is="topics[q].icon" :size="20" aria-hidden="true" />
      </span>
    </button>
  </section>
</template>

<style scoped>
.topic {
  background: var(--z-card-bg);
  background-image: var(--z-card-bg-image);
  transition:
    background-color 140ms,
    box-shadow 140ms;
}
.topic:hover {
  background: var(--z-color-bg-elevated);
  box-shadow: inset 0 0 0 1px var(--z-color-primary-border-hover);
}
.topic[aria-pressed='true'] {
  background: var(--z-color-primary-container);
  color: var(--z-color-primary-on-container);
  box-shadow: inset 0 0 0 2px var(--z-color-primary);
}
.topic[aria-pressed='true'] > span:last-child {
  background: var(--z-color-primary);
  color: var(--z-color-text-light-solid);
}
@media (max-width: 510px) {
  .topic {
    position: relative;
    padding-right: 10px;
  }
  .topic > span:last-child {
    position: absolute;
    right: 10px;
    top: 10px;
    width: 26px;
    height: 26px;
  }
  .topic > span:last-child svg {
    width: 16px;
  }
}
@media (max-width: 340px) {
  .topic > span:last-child {
    display: none;
  }
}
</style>
