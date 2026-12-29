import type { Ref } from 'vue'
import type { Choice } from '../types'
import { computed, watch } from 'vue'
import { api } from '../api'
import { useDesk } from '../desk'
import { useQuery } from './useQuery'

export function useAccounts(rows: Ref<Choice[]>) {
  const desk = useDesk()
  const ids = computed(() => rows.value.map(a => a.id))
  watch(ids, value => desk.visibleIds = value, { immediate: true })
  const summaries = useQuery(() => desk.canRead && desk.page === 'home' && !desk.catalogBusy && ids.value.length
    ? [
        desk.epoch,
        [desk.versions?.history, desk.versions?.badges],
        [desk.question, ids.value],
      ]
    : undefined, () => api.summaries(ids.value, desk.question), 60)
  watch(summaries.data, (data) => {
    if (data)
      desk.alarms = data.alarms
  })
  const records = computed(() => new Map(summaries.data.value?.items.map(item => [item.accountId, item])))
  return { records, summaryError: summaries.error, reloadSummaries: summaries.reload }
}
