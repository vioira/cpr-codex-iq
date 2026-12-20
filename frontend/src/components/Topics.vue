<script setup lang="ts">
import { Check } from '@lucide/vue'
import { useDesk } from '../desk'
import { questions, topics } from '../display'

const desk = useDesk()
</script>

<template>
  <section class="grid min-w-0 grid-cols-2 gap-2.5 md:grid-cols-4 md:gap-4" aria-label="选择题目">
    <button
      v-for="q in questions"
      :key="q"
      type="button"
      class="topic flex min-w-0 items-center gap-x-3 rounded-z-card px-4 py-3.5 text-left shadow-z-card"
      :aria-pressed="desk.question === q"
      :disabled="desk.busy === 'submit'"
      @click="desk.question = q"
    >
      <span class="topic-icon flex size-9 shrink-0 items-center justify-center rounded-z-lg" :class="topics[q].tone">
        <component :is="topics[q].icon" :size="20" aria-hidden="true" />
      </span>
      <span class="min-w-0">
        <span class="topic-name flex items-center gap-2 text-base leading-tight font-heavy">
          {{ topics[q].name }}
          <Check v-if="desk.question === q" :size="15" :stroke-width="3" class="text-z-primary-text" aria-hidden="true" />
        </span>
        <span class="mt-1 block text-z-xs leading-snug text-z-text-secondary max-[461px]:text-[11px] max-[336px]:hidden">{{ topics[q].desc }}</span>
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
.topic[aria-pressed='true'] .topic-icon {
  background: var(--z-color-primary);
  color: var(--z-color-text-light-solid);
}
@media (max-width: 879px), (max-height: 700px) {
  .topic {
    padding: 11px;
    gap: 8px;
  }
}
@media (max-width: 460px) {
  .topic {
    padding-inline: 9px;
    gap: 7px;
  }
  .topic-icon {
    width: 30px;
    height: 30px;
  }
  .topic-icon svg {
    width: 17px;
  }
  .topic-name {
    font-size: 14px;
    gap: 5px;
  }
}
</style>
