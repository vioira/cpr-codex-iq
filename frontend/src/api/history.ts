import type { HistoryFilter, HistoryPage } from '../types'
import { json } from './client'

export const historyApi = {
  history: (filter: HistoryFilter) => json<HistoryPage>('history/query', filter),
  summary: (filter: HistoryFilter) => json<HistoryPage>('history/summary', filter),
  clear: (revision: number) => json<{ cleared: boolean }>('history/clear', { revision }),
}
