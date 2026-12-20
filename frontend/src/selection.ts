import type { Choice, Job } from './types.ts'

export type AccountFilter = 'all' | 'available' | 'occupied' | 'selected'

export function permitted(a: Choice, occupied: ReadonlyMap<string, Job>) {
  return a.enabled && a.allowed && !occupied.has(a.id)
}

export function availableSelection(ids: string[], accounts: Choice[], occupied: ReadonlyMap<string, Job>) {
  const available = new Set(accounts.filter(a => permitted(a, occupied)).map(a => a.id))
  return ids.filter(id => available.has(id))
}

export function toggleSelection(selected: string[], rows: string[], value: boolean, capacity: number) {
  if (value) {
    const chosen = new Set(selected)
    for (const id of rows) {
      if (chosen.size >= capacity)
        break
      chosen.add(id)
    }
    return Array.from(chosen)
  }
  const removed = new Set(rows)
  return selected.filter(id => !removed.has(id))
}

export function matchAccount(a: Choice, text: string) {
  const query = text.trim().toLocaleLowerCase()
  return !query || [a.name, a.id, a.email].some(value => value?.toLocaleLowerCase().includes(query))
}

export function accountGroups(accounts: Choice[], search: string, occupied: ReadonlyMap<string, Job>, selected: ReadonlyMap<string, number>) {
  const all = accounts.filter(a => matchAccount(a, search))
  return {
    all,
    available: all.filter(a => permitted(a, occupied)),
    occupied: all.filter(a => occupied.has(a.id)),
    selected: all.filter(a => selected.has(a.id)),
  }
}

// 只在当前筛选的可选账号中连选。向上连选也按点击方向加入队列。
export function selectionRange(available: string[], anchor: string | undefined, target: string) {
  const end = available.indexOf(target)
  if (end < 0)
    return []
  const start = anchor === undefined
    ? -1
    : available.indexOf(anchor)
  if (start < 0)
    return [target]
  return start <= end
    ? available.slice(start, end + 1)
    : available.slice(end, start + 1).reverse()
}

export function latestByAccount(history: Job[]) {
  // 宿主将新归档的记录放在最前。并行完成时不能依据提交编号排序。
  const latest = new Map<string, Job>()
  for (const job of history) {
    if (!latest.has(job.account.id))
      latest.set(job.account.id, job)
  }
  return latest
}
