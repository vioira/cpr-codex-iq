import type { Health } from '../patrol'
import type { AccountPage, Choice, ClientKey, Question, Recent } from '../types'
import { ApiError, json } from './client'

export interface AccountSummary {
  accountId: string
  recent: Recent[]
  orderedIds: number[]
  patrol: { planId: number, planName: string, health: Health | null } | null
}
// 一个游标始终属于同一组密钥和模型。切换配置时直接丢弃整个目录，防止旧页混入。
function directory(clientKeyId: string, model: string) {
  const entries = new Map<string, Choice>()
  const seen = new Set<string>()
  let cursor: string | null | undefined
  return {
    entries,
    get more() { return cursor !== null },
    async next() {
      if (cursor === null)
        return
      const page = await json<AccountPage>('accounts/query', { clientKeyId, model, cursor: cursor ?? null })
      if (page.nextCursor !== null && (!page.nextCursor || seen.has(page.nextCursor)))
        throw new ApiError('账号列表发生变化，请刷新后重试')
      for (const choice of page.accounts)
        entries.set(choice.id, choice)
      cursor = page.nextCursor
      if (cursor)
        seen.add(cursor)
    },
  }
}

export const accountsApi = {
  keys: () => json<ClientKey[]>('keys'),
  models: (clientKeyId: string) => json<string[]>('models', { clientKeyId }),
  directory,
  allAccounts: async (clientKeyId: string, model: string, current: () => boolean) => {
    const source = directory(clientKeyId, model)
    while (source.more && current())
      await source.next()
    return Array.from(source.entries.values())
  },
  summaries: (accountIds: string[], question: Question) => json<{ items: AccountSummary[], alarms: number }>('accounts/summary', { accountIds, question }),
  access: (clientKeyId: string, model: string, accountIds: string[]) => json<Pick<Choice, 'id' | 'allowed' | 'modelRestricted'>[]>('accounts/access', { clientKeyId, model, accountIds }),
}
