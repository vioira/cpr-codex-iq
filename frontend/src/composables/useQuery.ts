import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { errorText } from '../api'

type QueryKey = [epoch: string, version: unknown, parameters?: unknown]

// 同一筛选条件刷新版本时保留原页，切换条件时立即移除旧结果。
// 每个视图最多保留 8 个已完成的查询，迟到的响应不能覆盖新页面。
export function useQuery<T>(key: () => QueryKey | undefined, read: () => Promise<T>, delay = 0) {
  const data = shallowRef<T>()
  const error = ref('')
  const loading = ref(false)
  const pages = new Map<string, T>()
  let generation = 0
  let timer = 0
  let scope = ''
  let pending: Promise<void> | undefined

  const identity = computed(() => {
    const input = key()
    if (input) {
      const [epoch, , parameters] = input
      return {
        id: JSON.stringify(input),
        scope: JSON.stringify([epoch, parameters]),
      }
    }
  })

  async function load(id: string, current: number) {
    try {
      const result = await read()
      if (current !== generation)
        return
      pages.set(id, result)
      if (pages.size > 8)
        pages.delete(pages.keys().next().value!)
      data.value = result
      error.value = ''
    }
    catch (e) {
      if (current === generation)
        error.value = errorText(e)
    }
    finally {
      if (current === generation)
        loading.value = false
    }
  }

  function update(force = false) {
    const current = ++generation
    window.clearTimeout(timer)
    pending = undefined
    loading.value = false
    const input = identity.value
    if (!input)
      return
    if (scope !== input.scope) {
      scope = input.scope
      data.value = undefined
    }
    error.value = ''
    if (!force && pages.has(input.id)) {
      data.value = pages.get(input.id)
      return
    }
    loading.value = true
    if (delay && !force)
      timer = window.setTimeout(() => { pending = load(input.id, current) }, delay)
    else
      pending = load(input.id, current)
    return pending
  }

  watch(() => identity.value?.id, () => update(), { immediate: true })
  onScopeDispose(() => {
    generation++
    window.clearTimeout(timer)
  })
  return {
    data,
    error,
    loading,
    reload: () => update(true),
    settled: () => pending,
  }
}
