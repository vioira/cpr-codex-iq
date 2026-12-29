import type { Ref } from 'vue'
import type { Overview, PatrolAction } from '../patrol'
import type { Limits, Versions } from '../types'
import { computed, nextTick, ref, watch } from 'vue'
import { api, errorText } from '../api'
import { useQuery } from './useQuery'

export function usePatrol(active: Ref<boolean>, epoch: Ref<string>, versions: Ref<Versions | undefined>, limits: Ref<Limits | undefined>, serverNow: () => number, sync: () => Promise<void>) {
  const busy = ref(false)
  const error = ref('')
  const day = ref(0)
  const query = useQuery(() => active.value && versions.value
    ? [
        epoch.value,
        [versions.value.plans, day.value],
      ]
    : undefined, api.plans)
  const empty: Overview = {
    revision: 0,
    plans: [],
    historyCount: 0,
    resetAt: null,
    stats: {
      total: 0,
      alarms: 0,
      normal: 0,
      review: 0,
      pending: 0,
    },
  }
  const data = computed(() => ({
    maxDaily: limits.value?.maxDaily ?? 10000,
    maxMembers: limits.value?.maxMembers ?? 1000,
    maxPlans: limits.value?.maxPlans ?? 8,
    historyLimit: limits.value?.historyLimit ?? 100,
    ...(query.data.value ?? empty),
  }))

  // 按各计划固定的 UTC 偏移计算最早的日界线，跨日只更新计划卡片。
  watch([
    active,
    () => data.value.resetAt,
  ], ([enabled, resetAt], _, cleanup) => {
    if (!enabled || !resetAt)
      return
    const timer = window.setTimeout(() => day.value++, Math.max(0, resetAt - serverNow()) + 100)
    cleanup(() => window.clearTimeout(timer))
  })

  async function change(action: PatrolAction) {
    if (busy.value)
      return
    busy.value = true
    error.value = ''
    try {
      const result = await api.changePatrol(action)
      return result.id
    }
    catch (e) {
      error.value = errorText(e)
    }
    finally {
      await sync()
      await nextTick()
      await query.settled()
      busy.value = false
    }
  }
  return {
    data,
    busy,
    error,
    syncError: query.error,
    loading: query.loading,
    refresh: query.reload,
    change,
  }
}
