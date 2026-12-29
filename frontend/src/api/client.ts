import type { BridgeResponse } from '../types'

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

export async function request(path: string, data?: unknown) {
  const host = window.codexProxyPlugin
  if (host?.version !== 2)
    throw new ApiError(missingHost)
  const target = `v2/${path}`
  const response = await bridge(path, () => host.request(data === undefined
    ? { method: 'GET', path: target }
    : {
        method: 'POST',
        path: target,
        contentType: 'application/json',
        body: JSON.stringify(data),
      }))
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

export async function json<T>(path: string, data?: unknown): Promise<T> {
  const { body } = await request(path, data)
  return JSON.parse(decoder.decode(body))
}

// 管理桥至多 8 个在途请求。为长等待和用户操作保留名额。
const waiting: (() => void)[] = []
let active = 0
async function bridge(path: string, run: () => Promise<BridgeResponse>) {
  if (path === 'watch')
    return run()
  if (active >= 5)
    await new Promise<void>(resolve => waiting.push(resolve))
  else
    active++
  try {
    return await run()
  }
  finally {
    const next = waiting.shift()
    if (next)
      next()
    else
      active--
  }
}
