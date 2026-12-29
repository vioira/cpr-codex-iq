import type { Ref } from 'vue'
import type { Limits, Queue } from '../types'
import { computed } from 'vue'

export function useQueue(queue: Ref<Queue | undefined>, limits: Ref<Limits | undefined>) {
  const pending = computed(() => queue.value?.pending ?? [])
  const concurrency = computed(() => queue.value?.concurrency ?? 1)
  const occupied = computed(() => new Map(pending.value.map(j => [j.account.id, j])))
  const capacity = computed(() => Math.max(0, (limits.value?.maxPending ?? 100) - pending.value.length))
  return {
    pending,
    concurrency,
    occupied,
    capacity,
  }
}
