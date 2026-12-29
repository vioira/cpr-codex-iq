import type { Member, Overview, PatrolAction } from './patrol'
import type { AccountPage, Action, Choice, ClientKey, Prompts, PuzzleKind, Report, Snapshot, Submission } from './types'

const decoder = new TextDecoder()
const missingHost = '请从 Codex Proxy 的插件管理页面打开测评'

export class ApiError extends Error {
  status: number
  constructor(message: string, status = 0) {
    super(message)
    this.status = status
  }
}

export function errorText(error: unknown) {
  return error instanceof ApiError
    ? error.message
    : '暂时无法连接插件，请刷新后重试'
}

async function request(path: string, data?: unknown) {
  const host = window.codexProxyPlugin
  if (host?.version !== 2)
    throw new ApiError(missingHost)
  const target = `api/${path}`
  const response = await host.request(data === undefined
    ? { method: 'GET', path: target }
    : {
        method: 'POST',
        path: target,
        contentType: 'application/json',
        body: JSON.stringify(data),
      })
  if (response.status < 200 || response.status >= 300) {
    let message = ''
    try {
      const error = JSON.parse(decoder.decode(response.body))
      if (typeof error?.message === 'string')
        message = error.message
    }
    catch {}
    throw new ApiError(message || '插件请求失败，请稍后重试', response.status)
  }
  return response
}

async function json<T>(path: string, data?: unknown): Promise<T> {
  const { body } = await request(path, data)
  return JSON.parse(decoder.decode(body))
}

export const api = {
  status: () => json<Snapshot>('status'),
  patrol: () => json<Overview>('patrol'),
  members: (id: number) => json<Member[]>('patrol/accounts', { id }),
  changePatrol: (action: PatrolAction) => json<{ id: number, revision: number }>('patrol', action),
  keys: () => json<ClientKey[]>('keys'),
  models: (clientKeyId: string) => json<string[]>('models', { clientKeyId }),
  accounts: async (clientKeyId: string, model: string, current: () => boolean) => {
    const choices = new Map<string, Choice>()
    const seen = new Set<string>()
    let cursor: string | null = null
    do {
      const next: AccountPage = await json<AccountPage>('accounts', { clientKeyId, model, cursor })
      if (!current())
        return []
      for (const choice of next.accounts)
        choices.set(choice.id, choice)
      cursor = next.nextCursor
      if (cursor && seen.has(cursor))
        throw new ApiError('账号列表发生变化，请刷新后重试')
      if (cursor)
        seen.add(cursor)
    } while (cursor)
    return Array.from(choices.values())
  },
  submit: (payload: Submission) => json<{ batch: number, duplicate: boolean }>('submit', payload),
  control: (action: Action) => json<{ paused: boolean, concurrency: number }>('control', action),
  clear: (revision: number) => json<{ cleared: boolean }>('clear', { revision }),
  report: (id: number) => json<Report>('report', { id }),
  rescore: (id: number) => json<{ id: number }>('rescore', { id }),
  questions: () => json<Prompts>('questions'),
  image: async (kind: PuzzleKind) => {
    const { body, contentType } = await request(kind)
    return new Promise<string>((resolve, reject) => {
      const reader = new FileReader()
      reader.onload = () => resolve(String(reader.result))
      reader.onerror = () => reject(new ApiError('无法读取题图'))
      reader.readAsDataURL(new Blob([body], { type: contentType }))
    })
  },
}
