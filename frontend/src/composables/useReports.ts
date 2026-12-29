import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { api, errorText } from '../api'

export function useReports(current: () => number) {
  const result = shallowRef<Awaited<ReturnType<typeof api.report>>>()
  const loading = ref(false)
  const error = ref('')
  let generation = 0
  async function reload() {
    const request = ++generation
    const id = current()
    loading.value = true
    error.value = ''
    try {
      const detail = await api.report(id)
      if (request === generation)
        result.value = detail
    }
    catch (e) {
      if (request === generation)
        error.value = errorText(e)
    }
    finally {
      if (request === generation)
        loading.value = false
    }
  }
  watch(current, reload, { immediate: true })
  onScopeDispose(() => generation++)
  const data = computed(() => result.value?.job.id === current()
    ? result.value
    : undefined)
  return { data, loading, error, reload }
}
