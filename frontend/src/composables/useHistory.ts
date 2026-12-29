import type { HistoryFilter, Question, Status } from '../types'
import { computed, onDeactivated, ref, watch } from 'vue'
import { api } from '../api'
import { useDesk } from '../desk'
import { formatTime, jobTime, questionLabel, statuses } from '../display'
import { useQuery } from './useQuery'

export function useHistory() {
  const desk = useDesk()
  const page = ref(1)
  const pageSize = ref(10)
  const keyword = ref('')
  const question = ref('all')
  const status = ref('all')
  const filter = computed<HistoryFilter>(() => ({
    keyword: keyword.value.trim(),
    question: question.value === 'all'
      ? undefined
      : question.value as Question,
    status: status.value === 'all'
      ? undefined
      : status.value as Status,
  }))
  const result = useQuery(() => desk.page === 'history' && desk.canRead
    ? [
        desk.epoch,
        desk.versions?.history,
        [page.value, pageSize.value, filter.value],
      ]
    : undefined, () => api.history({ ...filter.value, page: page.value, pageSize: pageSize.value }), 90)

  const total = computed(() => result.data.value?.total ?? 0)
  const summary = computed(() => {
    const version = result.data.value?.version
    const query = filter.value
    if (version === undefined || !total.value || result.loading.value || result.error.value)
      return ''
    return async () => {
      const result = await api.summary({ ...query, version })
      return JSON.stringify(result.items.map(job => ({
        账号: job.account.name,
        题目: questionLabel(job),
        请求模型: job.spec.model,
        返回模型: job.observedModel,
        推理强度: job.spec.effort,
        状态: statuses[job.status],
        结果: job.summary,
        耗时: jobTime(job),
        用量: job.tokens,
        时间: formatTime(job.finishedAt, true),
        批次: job.batch,
      })), null, 2)
    }
  })
  watch([keyword, question, status, pageSize], () => page.value = 1)
  watch(result.data, (data) => {
    if (data)
      page.value = Math.max(1, Math.min(page.value, Math.ceil(data.total / pageSize.value)))
  })
  onDeactivated(() => {
    keyword.value = ''
    question.value = 'all'
    status.value = 'all'
    page.value = 1
  })
  return {
    page,
    pageSize,
    keyword,
    question,
    status,
    summary,
    total,
    ...result,
  }
}
