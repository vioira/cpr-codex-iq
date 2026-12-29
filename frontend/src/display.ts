import type { Choice, ClientKey, Effort, Job, Question, Status, Tokens } from './types'
import { Bird, Candy, Fingerprint, Puzzle } from '@lucide/vue'

export const topics = {
  candy: {
    name: '糖果题',
    desc: '逻辑推理 · 自动判分',
    icon: Candy,
    tone: 'bg-z-primary-container text-z-primary-on-container',
    calls: 1,
  },
  fingerprint: {
    name: '指纹检测',
    desc: '模型识别 · 3 轮采样',
    icon: Fingerprint,
    tone: 'bg-z-success-container text-z-success-on-container',
    calls: 3,
  },
  pelican: {
    name: '画鹈鹕',
    desc: 'SVG · 动画预览',
    icon: Bird,
    tone: 'bg-z-warning-container text-z-warning-on-container',
    calls: 1,
  },
  pompeii: {
    name: '庞贝',
    desc: '视觉拼图 · F1 评分',
    icon: Puzzle,
    tone: 'bg-z-error-container text-z-error-on-container',
    calls: 1,
  },
} as const
export const questions = Object.keys(topics) as Question[]

export function accountSubtitle(account: Choice) {
  return account.email && account.email !== account.name
    ? account.email
    : `ID · ${account.id.slice(-8)}`
}

export function keyLabel(keys: ClientKey[], id: string) {
  return keys.find(key => key.id === id)?.name || `ID · ${id.slice(-8)}`
}

export const efforts: Record<Effort, string> = {
  auto: '模型默认',
  none: '关闭',
  minimal: '极低',
  low: '低',
  medium: '中',
  high: '高',
  xhigh: '超高',
  max: '最大',
  ultra: '极致',
  persistent: '持续推理',
}

export function effortLabel(value: Effort) {
  return value === 'auto'
    ? efforts[value]
    : `${efforts[value]} · ${value}`
}

export const effortOptions = (Object.keys(efforts) as Effort[]).map(value => ({
  value,
  label: effortLabel(value),
}))

export const statuses: Record<Status, string> = {
  queued: '排队中',
  running: '测试中',
  cancelling: '停止中',
  completed: '已完成',
  cancelled: '已取消',
  failed: '失败',
  interrupted: '已中断',
}

export function summaryTone(job: Pick<Job, 'status' | 'summary'>) {
  if (job.status === 'failed' || job.summary.startsWith('错误'))
    return 'danger'
  if (job.status === 'interrupted' || job.summary.startsWith('待人工'))
    return 'warning'
  if (job.status === 'cancelled')
    return 'default'
  if (job.summary.startsWith('正确'))
    return 'success'
  return 'primary'
}

export function resultLabel(job: Pick<Job, 'status' | 'summary'>) {
  return job.status === 'completed'
    ? job.summary
    : statuses[job.status]
}

export function questionLabel({ spec }: Pick<Job, 'spec'>) {
  return topics[spec.question].name + (spec.rp040 ? ' RP040 v3' : '')
}

export function formatTime(time: number | null, full = false) {
  if (!time)
    return '—'
  const date = new Date(time)
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${(full
    ? `${date.getFullYear()}-`
    : '') + pad(date.getMonth() + 1)}-${pad(date.getDate())} ${
    pad(date.getHours())}:${pad(date.getMinutes())}${full
    ? `:${pad(date.getSeconds())}`
    : ''}`
}

export function duration(ms: number | null): string {
  if (ms === null)
    return '—'
  const safe = Math.max(0, ms)
  if (safe < 1000)
    return `${Math.floor(safe)} ms`
  if (safe < 60000)
    return `${(safe / 1000).toFixed(1)} 秒`
  return `${Math.floor(safe / 60000)} 分 ${Math.floor((safe % 60000) / 1000)} 秒`
}

export function jobTime(job: Pick<Job, 'startedAt' | 'finishedAt'>) {
  return duration(job.startedAt && job.finishedAt
    ? job.finishedAt - job.startedAt
    : null)
}

export function amount(n: number | null) {
  return n === null
    ? '—'
    : n.toLocaleString('zh-CN')
}

export function totalTokens(t: Tokens) {
  return t.input === null || t.output === null
    ? null
    : t.input + t.output
}

export function nonce() {
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  return Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('')
}
