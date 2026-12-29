import { accountsApi } from './api/accounts'
import { historyApi } from './api/history'
import { patrolApi } from './api/patrol'
import { queueApi } from './api/queue'
import { reportsApi } from './api/reports'

export { ApiError, errorText } from './api/client'
export const api = {
  ...accountsApi,
  ...historyApi,
  ...patrolApi,
  ...queueApi,
  ...reportsApi,
}
