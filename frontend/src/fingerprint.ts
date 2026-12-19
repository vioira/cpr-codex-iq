import type { Analysis } from './scoring'
import type { Report } from './types'
import { api, ApiError } from './api'
import { scoreSamples } from './scoring'

let bank: Promise<unknown> | undefined
let chain = Promise.resolve()
const inFlight = new Map<number, Promise<Analysis>>()
const cache = new Map<number, Analysis>()

function library() {
  bank ??= api.bank().catch((error) => {
    bank = undefined
    throw error
  })
  return bank
}

export function clearAnalyses() {
  cache.clear()
}

export async function analyze(id: number, report?: Report): Promise<Analysis> {
  const known = cache.get(id)
  if (known)
    return known
  const active = inFlight.get(id)
  if (active)
    return active
  // 管理页沙箱禁用 Worker，逐份分析并在两份报告之间让出主线程
  const task = chain.then(async () => {
    const record = report ?? await api.report(id)
    if (record.id !== id || record.verdict?.kind !== 'fingerprint')
      throw new ApiError('指纹记录已失效')
    const data = await library()
    await new Promise<void>(resolve => window.setTimeout(resolve, 30))
    const value = scoreSamples(record, data)
    if (cache.size >= 100)
      cache.delete(cache.keys().next().value!)
    cache.set(id, value)
    return value
  }).finally(() => inFlight.delete(id))
  chain = task.then(() => {}, () => {})
  inFlight.set(id, task)
  return task
}
