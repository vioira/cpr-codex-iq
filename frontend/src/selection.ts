import type { Choice, Job } from './types.ts'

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
