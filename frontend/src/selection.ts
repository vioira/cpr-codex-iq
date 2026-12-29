import type { Choice, Job, Spec } from './types.ts'

export type AccountFilter = 'all' | 'available' | 'occupied' | 'selected'

export function permitted(a: Choice, occupied: ReadonlyMap<string, Job>) {
  return a.enabled && a.allowed && !occupied.has(a.id)
}

export function accountRestriction(a: Choice) {
  if (!a.enabled)
    return { label: '已停用', hint: '请在宿主的账号管理中检查启用状态' }
  if (!a.allowed) {
    return a.modelRestricted
      ? { label: '模型受限', hint: '当前密钥可访问此账号，但该账号或分组不允许使用所选模型。可切换模型后再试' }
      : { label: '密钥受限', hint: '当前密钥不能访问此账号。请检查密钥绑定的分组，或切换密钥后再试' }
  }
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

export function moveSelection(selected: string[], id: string, offset: -1 | 1) {
  const index = selected.indexOf(id)
  const target = index + offset
  if (index < 0 || target < 0 || target >= selected.length)
    return selected
  const next = [...selected]
  next.splice(index, 1)
  next.splice(target, 0, id)
  return next
}

export interface AccountHistory {
  all: Job[]
  matching: Job[]
}

function sameSpec(a: Spec, b: Spec) {
  return a.question === b.question && a.clientKeyId === b.clientKeyId
    && a.model === b.model && a.effort === b.effort
    && (a.question !== 'pompeii' || a.rp040 === b.rp040)
}

export function historyByAccount(history: Job[], spec: Spec) {
  // 宿主将新归档的记录放在最前。并行完成时不能依据提交编号排序。
  const groups = new Map<string, AccountHistory>()
  for (const job of history) {
    const id = job.account.id
    const records: AccountHistory = groups.get(id) ?? { all: [], matching: [] }
    records.all.push(job)
    if (sameSpec(job.spec, spec))
      records.matching.push(job)
    groups.set(id, records)
  }
  return groups
}
