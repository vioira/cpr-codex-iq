import type { Member, Overview, PatrolAction, PatrolRow } from './patrol'
import type { Snapshot } from './types'
import { computed, ref, shallowRef } from 'vue'
import { api, errorText } from './api'
import { accountStates, isAlarm } from './patrol'

export function createPatrol(sync: () => Promise<void>) {
  const data = shallowRef<Overview>({
    revision: 0,
    plans: [],
    history: [],
    historyLimit: 100,
    maxDaily: 10000,
    maxPlans: 8,
    maxMembers: 1000,
  })
  const members = shallowRef(new Map<number, Member[]>())
  const busy = ref(false)
  const error = ref('')
  const syncError = ref('')
  const loading = ref(false)
  const rows = computed<PatrolRow[]>(() => data.value.plans.flatMap(plan =>
    (members.value.get(plan.id) ?? []).map(member => ({
      plan,
      member,
      health: member.recent[0] ?? 'pending',
    }))))
  const badges = computed(() => accountStates(rows.value))
  const alarms = computed(() => [
    ...badges.value.values(),
  ].filter(row => isAlarm(row.health)).length)

  let generation = 0
  let refreshAt = Infinity
  async function refresh(state: Snapshot) {
    if (state.patrolRevision === data.value.revision && state.now < refreshAt && !syncError.value)
      return
    const request = ++generation
    loading.value = true
    try {
      const overview = await api.patrol()
      const roster = new Map<number, Member[]>()
      let midnight = Infinity
      for (const plan of overview.plans) {
        if (request !== generation)
          return
        const offset = plan.config.offsetMinutes * 60000
        midnight = Math.min(midnight, (Math.floor((state.now + offset) / 86400000) + 1) * 86400000 - offset)
        const previous = data.value.plans.find(p => p.id === plan.id)
        const cached = members.value.get(plan.id)
        roster.set(plan.id, previous?.updated === plan.updated && cached
          ? cached
          : await api.members(plan.id))
      }
      if (request === generation) {
        data.value = overview
        members.value = roster
        refreshAt = midnight
        syncError.value = ''
      }
    }
    catch (e) {
      if (request === generation)
        syncError.value = errorText(e)
    }
    finally {
      if (request === generation)
        loading.value = false
    }
  }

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
      busy.value = false
    }
  }

  return {
    data,
    rows,
    badges,
    alarms,
    busy,
    loading,
    error,
    syncError,
    refresh,
    change,
  }
}
