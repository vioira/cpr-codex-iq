import type { Account, Job, Spec } from './types.ts'

export type Schedule
  = | { kind: 'interval', hours: number }
    | { kind: 'daily', minute: number }
    | { kind: 'weekly', weekday: number, minute: number }

export interface PatrolConfig {
  name: string
  spec: Spec
  scope: { kind: 'all' } | { kind: 'selected', accountIds: string[] }
  schedule: Schedule
  offsetMinutes: number
  dailyLimit: number
  consecutive: number
  minScore: number
}

export interface PatrolRun {
  batch: number
  startedAt: number
  finishedAt: number | null
  total: number
  finished: number
  alarms: number
  occupied: number
  unavailable: number
  limited: number
  cancelled: number
  error: string | null
}

export type PlanConfig = Omit<PatrolConfig, 'scope'> & { scope: { kind: 'all' | 'selected' } }
export interface Plan {
  id: number
  version: number
  config: PlanConfig
  enabled: boolean
  nextAt: number | null
  count: number
  used: number
  last: PatrolRun | null
}

export interface PlanDetail extends Plan {
  config: PatrolConfig
}

export interface PatrolFilter {
  page: number
  pageSize: number
  keyword?: string
  planId?: number
  accountId?: string
  alarms?: boolean
}

export type PatrolAction
  = | { action: 'save', id?: number, version: number, config: PatrolConfig }
    | { action: 'setEnabled', id: number, version: number, enabled: boolean }
    | { action: 'run', id: number, version: number, accountId?: string }
    | { action: 'stop', id: number, batch: number }
    | { action: 'delete', id: number, version: number }

export const states = {
  normal: '正常',
  watch: '待观察',
  degraded: '疑似降智',
  lowScore: 'F1 偏低',
  modelChanged: '疑似模型变化',
  requestError: '请求异常',
  review: '待复核',
  recovered: '已恢复',
  cancelled: '已停止',
  interrupted: '已中断',
  pending: '待巡检',
} as const
export type Health = keyof typeof states
export interface Member {
  account: Account
  waiting: boolean
  recent: Health[]
  streak: number
  lastId: number | null
  lastAt: number | null
  summary: string
  baseline: string | null
}
export interface PatrolEntry {
  planName: string
  health: Health
  job: Job
}
export interface Overview {
  revision: number
  plans: Plan[]
  stats: { total: number, normal: number, alarms: number, review: number, pending: number }
  historyCount: number
  resetAt: number | null
}

export const weekdays = [
  '周一',
  '周二',
  '周三',
  '周四',
  '周五',
  '周六',
  '周日',
]

export function isAlarm(state: Health) {
  return [
    'degraded',
    'modelChanged',
    'requestError',
    'lowScore',
  ].includes(state)
}

export function tone(state: Health) {
  if (isAlarm(state))
    return 'text-z-error-text bg-z-error-container'
  if (['recovered', 'normal'].includes(state))
    return 'text-z-success-text bg-z-success-container'
  if (['review', 'watch', 'interrupted'].includes(state))
    return 'text-z-warning-text bg-z-warning-container'
  return 'text-z-text-secondary bg-z-fill-tertiary'
}

export function isRunning(plan: Plan) {
  return plan.last?.finishedAt === null
}

export function pendingCount(run: PatrolRun) {
  return Math.max(0, run.total - run.finished - run.cancelled - run.occupied - run.limited - run.unavailable)
}

export function clockLabel(minute: number) {
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${pad(Math.floor(minute / 60))}:${pad(minute % 60)}`
}

export function zoneLabel(offset: number) {
  return `UTC${offset >= 0
    ? '+'
    : '-'}${clockLabel(Math.abs(offset))}`
}

// 按计划固定的 UTC 偏移显示调度时刻，浏览器切换时区不会改变计划上的时间。
export function planTime(timestamp: number, offsetMinutes: number) {
  return new Date(timestamp + offsetMinutes * 60000).toISOString().slice(5, 16).replace('T', ' ')
}

export function scheduleLabel(config: PlanConfig) {
  const s = config.schedule
  if (s.kind === 'interval')
    return `每 ${s.hours} 小时`
  return `${s.kind === 'daily'
    ? '每天'
    : weekdays[s.weekday - 1]} ${clockLabel(s.minute)}`
}

export function estimate(schedule: Schedule, count: number, calls: number, limit: number) {
  const round = count * calls
  const perDay = schedule.kind === 'interval'
    ? Math.ceil(24 / schedule.hours)
    : 1
  const peak = perDay * round
  const monthly = schedule.kind === 'weekly'
    ? [4 * round, 5 * round]
    : schedule.kind === 'daily'
      ? [30 * round]
      : [
          ...new Set([Math.floor(720 / schedule.hours) * round, Math.ceil(720 / schedule.hours) * round]),
        ]
  return {
    round,
    peak,
    month: monthly.join('–'),
    capped: peak > limit,
  }
}

export interface PatrolRow {
  plan: Plan
  member: Member
  health: Health
}

export function accountStates(rows: PatrolRow[]) {
  // 多个计划覆盖同一账号时优先显示异常，其次显示最新结果。
  const result = new Map<string, PatrolRow>()
  const priority = (row: PatrolRow) => isAlarm(row.health)
    ? 2
    : row.health === 'pending'
      ? 0
      : 1
  for (const row of rows) {
    const old = result.get(row.member.account.id)
    if (!old || priority(row) > priority(old)
      || (priority(row) === priority(old) && (row.member.lastAt ?? 0) > (old.member.lastAt ?? 0))) {
      result.set(row.member.account.id, row)
    }
  }
  return result
}
