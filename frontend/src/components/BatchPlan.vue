<script setup lang="ts">
import { ZButton, ZCard, ZIconButton } from '@codex-proxy/ui'
import { ArrowDown, ArrowUp, ChevronDown, Layers, ListPlus, Play, X } from '@lucide/vue'
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import { useDesk } from '../desk'
import { accountSubtitle, efforts, questionLabel, topics } from '../display'
import { moveSelection } from '../selection'

defineProps<{ compact: boolean }>()
const emit = defineEmits<{ submit: [], remove: [ids: string[]] }>()
const desk = useDesk()
const list = useTemplateRef('list')
const folded = ref(false)
const submitting = computed(() => desk.busy === 'submit')
const slots = computed(() => desk.snapshot?.paused
  ? 0
  : Math.max(0, desk.concurrency - desk.pending.length))

async function move(id: string, offset: -1 | 1) {
  desk.selection = moveSelection(desk.selection, id, offset)
  await nextTick()
  const row = list.value?.children[desk.selection.indexOf(id)]
  row?.scrollIntoView({ block: 'nearest' })
  // 移到边界后，原来的方向按钮已禁用，键盘焦点留在当前账号。
  if (document.activeElement === document.body)
    row?.querySelector<HTMLButtonElement>('button:enabled')?.focus({ preventScroll: true })
}

async function remove(index?: number) {
  emit('remove', index === undefined
    ? desk.selection
    : desk.selection.slice(index, index + 1))
  await nextTick()
  if (!list.value) {
    document.getElementById('account-title')?.focus({ preventScroll: true })
    return
  }
  const next = Math.min(index ?? 0, list.value.children.length - 1)
  list.value.children[next]?.querySelector<HTMLButtonElement>('.remove')?.focus()
}
</script>

<template>
  <ZCard padding="compact" class="batch-plan flex min-h-0 min-w-0 flex-col" aria-labelledby="batch-title">
    <header class="flex shrink-0 items-center gap-2">
      <h2 id="batch-title" class="section-title">
        批次编排
      </h2>
      <span class="count">{{ desk.selection.length }}</span>
      <span v-if="compact" class="truncate text-z-sm text-z-text-secondary">{{ questionLabel(desk) }}</span>
      <ZButton class="ml-auto" size="small" variant="link" type="primary" :disabled="submitting" @click="remove()">
        清空
      </ZButton>
      <ZIconButton
        v-if="compact" size="small" :aria-label="folded ? '展开启动顺序' : '收起启动顺序'"
        :aria-expanded="!folded" aria-controls="batch-order" @click="folded = !folded"
      >
        <ChevronDown :size="16" :class="{ 'rotate-180': folded }" />
      </ZIconButton>
    </header>
    <div v-if="!compact" class="plan-spec my-3 grid shrink-0 gap-2 rounded-z-lg bg-z-fill-alter p-3 text-z-sm text-z-text-secondary">
      <div class="flex min-w-0 items-center gap-2">
        <span class="grid size-7 shrink-0 place-items-center rounded-z" :class="topics[desk.question].tone">
          <component :is="topics[desk.question].icon" :size="16" aria-hidden="true" />
        </span>
        <strong class="shrink-0 text-z-text">{{ questionLabel(desk) }}</strong>
        <span class="ml-auto truncate" :title="desk.model">{{ desk.model }} · {{ efforts[desk.effort] }}</span>
      </div>
      <div class="flex min-w-0 items-center gap-2">
        <span class="truncate" :title="desk.keyName">{{ desk.keyName }}</span>
        <span class="shrink-0">· 每个账号 {{ topics[desk.question].calls }} 次请求</span>
        <span class="ml-auto inline-flex shrink-0 items-center gap-1"><Layers :size="14" aria-hidden="true" />并行 {{ desk.concurrency }}</span>
      </div>
    </div>
    <h3 v-if="!compact" class="flex items-center gap-2 font-bold">
      启动顺序
      <span v-if="desk.snapshot?.paused" class="text-z-sm font-normal text-z-warning-text">队列已暂停</span>
    </h3>
    <ol v-show="!compact || !folded" id="batch-order" ref="list" class="cp-scrollbar mt-1 min-h-0 flex-1 overflow-y-auto" aria-label="启动顺序">
      <li v-for="(a, i) in desk.selectedAccounts" :key="a.id" class="flex items-center gap-2 py-2">
        <span class="order">{{ i + 1 }}</span>
        <div class="min-w-0 flex-1">
          <strong class="block truncate text-z-sm" :title="`${a.name} · ${accountSubtitle(a)}`">{{ a.name || a.id }}</strong>
          <span v-if="!compact" class="text-z-xs" :class="i < slots ? 'text-z-success-text' : 'text-z-text-secondary'">
            {{ i < slots ? '预计立即启动' : '等待调度' }}
          </span>
        </div>
        <div class="flex shrink-0">
          <ZIconButton size="small" :disabled="submitting || i === 0" :aria-label="`上移 ${a.name || a.id}`" title="上移" @click="move(a.id, -1)">
            <ArrowUp :size="15" />
          </ZIconButton>
          <ZIconButton size="small" :disabled="submitting || i === desk.selection.length - 1" :aria-label="`下移 ${a.name || a.id}`" title="下移" @click="move(a.id, 1)">
            <ArrowDown :size="15" />
          </ZIconButton>
          <ZIconButton class="remove" size="small" :aria-label="`从本批移除 ${a.name || a.id}`" title="移除" :disabled="submitting" @click="remove(i)">
            <X :size="15" />
          </ZIconButton>
        </div>
      </li>
    </ol>
    <footer class="mt-2 grid shrink-0 items-center gap-2 border-t border-z-border-secondary pt-3">
      <div class="flex flex-wrap items-center justify-between gap-x-2" role="status">
        <span v-if="!compact" class="font-bold">{{ desk.selection.length }} 个账号</span>
        <span v-if="desk.selection.length > desk.capacity" class="text-z-sm text-z-warning-text">仅余 {{ desk.capacity }} 个名额</span>
        <span v-else class="text-z-sm text-z-text-secondary">预计 <b class="text-z-primary-text">{{ desk.estimated }}</b> 次请求</span>
      </div>
      <ZButton :icon="desk.pending.length ? ListPlus : Play" type="primary" :loading="submitting" :disabled="!desk.canStart" @click="emit('submit')">
        {{ desk.pending.length ? '加入队列' : '批量测试' }}
      </ZButton>
    </footer>
  </ZCard>
</template>

<style scoped>
.section-title {
  font-size: 1.05rem;
}
.plan-spec {
  grid-template-columns: minmax(0, 1fr);
}
ol {
  flex-basis: auto;
}
.order {
  display: grid;
  place-items: center;
  flex: none;
  min-width: 23px;
  height: 23px;
  border-radius: 99px;
  padding-inline: 3px;
  background: var(--z-color-primary-container);
  color: var(--z-color-primary-text);
  font-size: var(--z-font-size-xs);
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}
@media (min-width: 880px) and (max-height: 720px) {
  .plan-spec {
    margin-block: 6px;
    padding: 8px;
    gap: 3px;
  }
  li {
    padding-block: 4px;
  }
  footer {
    grid-template-columns: 1fr auto;
    margin-top: 4px;
    padding-top: 8px;
  }
}
@media (max-width: 879px) {
  .batch-plan {
    position: sticky;
    bottom: 0;
    z-index: 15;
    padding: 8px 12px 10px;
    box-shadow:
      var(--z-card-shadow),
      0 -4px 18px var(--z-color-fill-secondary);
  }
  ol {
    flex: 0 1 auto;
    max-height: clamp(5rem, calc(var(--plugin-viewport-height, 100dvh) * 0.2), 10rem);
  }
  li {
    padding-block: 3px;
  }
  li :deep(button) {
    width: 34px;
    height: 34px;
  }
  footer {
    grid-template-columns: minmax(0, 1fr) auto;
    margin-top: 4px;
    padding-top: 8px;
  }
}
</style>
