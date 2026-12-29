import type { Member, Overview, PatrolAction, PatrolEntry, PatrolFilter, PlanDetail } from '../patrol'
import type { Archive, Page } from '../types'
import { json } from './client'

const commands = {
  save: 'plans/save',
  setEnabled: 'plans/enable',
  delete: 'plans/delete',
  run: 'runs/start',
  stop: 'runs/stop',
}

export interface MemberResult {
  planId: number
  member: Member
  orderedIds: number[]
}

export const patrolApi = {
  plans: () => json<Overview>('patrol/plans'),
  plan: (id: number) => json<PlanDetail>('patrol/plan', { id }),
  members: (filter: PatrolFilter) => json<Page<MemberResult>>('patrol/members', filter),
  patrolHistory: (filter: PatrolFilter) => json<Archive<PatrolEntry>>('patrol/history', filter),
  changePatrol: ({ action, ...payload }: PatrolAction) => json<{ id: number, revision: number }>(`patrol/${commands[action]}`, payload),
}
