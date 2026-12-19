import type { AccountPage, Action, ClientKey, Prompts, Report, Snapshot, Submission } from './types'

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
        ...(data instanceof ArrayBuffer
          ? { contentType: 'image/png', body: data }
          : {
              contentType: 'application/json',
              body: JSON.stringify(data),
            }),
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
  return response.body
}

async function json<T>(path: string, data?: unknown): Promise<T> {
  const raw = await request(path, data)
  return JSON.parse(decoder.decode(raw))
}

export const api = {
  status: () => json<Snapshot>('status'),
  keys: () => json<ClientKey[]>('keys'),
  models: (clientKeyId: string) => json<string[]>('models', { clientKeyId }),
  accountPage: (clientKeyId: string, model: string, cursor: string | null) =>
    json<AccountPage>('accounts', { clientKeyId, model, cursor }),
  submit: (payload: Submission) => json<{ batch: number, duplicate: boolean }>('submit', payload),
  control: (action: Action) => json<{ paused: boolean }>('control', action),
  clear: (revision: number) => json<{ cleared: boolean }>('clear', { revision }),
  report: (id: number) => json<Report>('report', { id }),
  questions: () => json<Prompts>('questions'),
  importImage: (bytes: ArrayBuffer) => json<{ ready: boolean }>('rp040', bytes),
  image: async (kind: 'puzzle' | 'solution') => {
    const image = await request(kind)
    return new Promise<string>((resolve, reject) => {
      const reader = new FileReader()
      reader.onload = () => resolve(String(reader.result))
      reader.onerror = () => reject(new ApiError('无法读取题图'))
      reader.readAsDataURL(new Blob([image], { type: 'image/jpeg' }))
    })
  },
  bank: async () => {
    const parts = await Promise.all([0, 1, 2].map(index => request(`bank/${index}`)))
    return JSON.parse(await new Blob(parts).text()) as unknown
  },
}
