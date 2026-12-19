// 只连接集成测试启动的回环宿主，不接受外部网关地址。
import assert from 'node:assert/strict'
import { createHash, randomUUID } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { setTimeout as wait } from 'node:timers/promises'

export const origin = 'http://127.0.0.1:28382'
const upstream = 'http://127.0.0.1:28482'
const names = ['竹影 · 开发组', '白露 · 日常', '青岚 · 备用', '星野 · 产品组', '云端 · 视觉', '海盐 · 研究组']
let cookies = []

export async function eventually(description, check, limit = 20000) {
  const start = Date.now()
  while (Date.now() - start < limit) {
    const value = await check()
    if (value)
      return value
    await wait(150)
  }
  throw new Error(`等待超时 · ${description}`)
}

export async function mock(config) {
  const response = config
    ? await fetch(upstream + '/config', { method: 'POST', body: JSON.stringify(config) })
    : await fetch(upstream + '/log')
  assert.ok(response.ok)
  return response.json()
}

async function http(path, data, binary = false) {
  const headers = { origin, cookie: cookies.join('; ') }
  if (data !== undefined)
    headers['content-type'] = binary ? 'application/gzip' : 'application/json'
  const result = await fetch(origin + path, {
    method: data === undefined ? 'GET' : 'POST',
    headers,
    body: binary ? data : JSON.stringify(data),
    signal: AbortSignal.timeout(20000),
  })
  if (path === '/api/auth/login')
    cookies = result.headers.getSetCookie().map(s => s.split(';')[0])
  const content = result.headers.get('content-type') || ''
  const body = content.includes('application/json') ? await result.json() : await result.arrayBuffer()
  return { status: result.status, body: body?.data ?? body }
}

async function call(...args) {
  const { status, body } = await http(...args)
  assert.ok(status >= 200 && status < 300, `${args[0]} · HTTP ${status}`)
  return body
}

async function fixtures(archive) {
  const list = await call('/api/admin/accounts?page=1&pageSize=30&provider=openai')
  assert.equal(list.items.length, 0, '仅允许在空白的临时宿主上写入测试数据')
  await call('/api/admin/client-keys/create', {
    name: '测评专用', groupIds: [], maxConcurrency: 0, requestsPerMinute: 0,
  })
  for (const [index, name] of names.entries()) {
    await call('/api/admin/accounts/import', {
      provider: 'openai',
      data: {
        authentication_kind: 'api_key', name,
        base_url: `${upstream}/test-${index}/v1`,
        api_key: 'sk-mock-' + randomUUID(), protocol: 'responses', transport: 'http',
      },
    })
  }
  const bytes = await readFile(archive)
  const sha = createHash('sha256').update(bytes).digest('hex')
  const path = '/api/admin/plugins/artifacts/upload'
  const result = await call(path + '/verify', bytes, true)
  assert.equal(result.metadata.sha256, sha)
  assert.equal(result.metadata.pluginId, 'cpr.codex-iq')
  await call(path + '?sha256=' + sha, bytes, true)
}

export async function connect(archive) {
  assert.ok(process.env.IQ_TEST_ADMIN, '未设置测试宿主密码')
  await call('/api/auth/login', { mode: 'admin', password: process.env.IQ_TEST_ADMIN })
  if (archive)
    await fixtures(archive)
  const target = await eventually('管理页注册', async () => {
    const extensions = await call('/api/admin/plugins/extensions')
    return extensions.find(e => e.pages.some(p => p.id === 'codex-iq'))?.target
  })
  const path = '/api/admin/plugins/extensions/' +
    [target.instanceId, target.artifactSha256, target.revision].join('/') + '/api/api/'
  const api = (name, data) => call(path + name, data)
  api.http = (name, data) => http(path + name, data)
  api.route = `/plugins/${target.instanceId}/codex-iq`
  api.cookies = cookies.map((item) => {
    const [name, ...value] = item.split('=')
    return { name, value: value.join('='), url: origin }
  })
  api.clientKeyId = (await api('keys')).find(k => k.enabled && k.name === '测评专用')?.id
  assert.ok(api.clientKeyId)
  await eventually('模拟上游目录可用', async () => {
    const models = await api.http('models', { clientKeyId: api.clientKeyId })
    return models.status === 200 && models.body.includes('gpt-5.4')
  })
  const { accounts } = await api('accounts', { clientKeyId: api.clientKeyId, model: 'gpt-5.4' })
  api.ids = names.map(name => accounts.find(a => a.name === name && a.enabled && a.allowed)?.id)
  assert.ok(api.ids.every(Boolean), '模拟账号未全部启用')
  api.idle = () => eventually('队列完成', async () => {
    const state = await api('status')
    return !state.pending.length && state
  }, 45000)
  api.batch = (question, indices, effort = 'auto') => ({
    nonce: randomUUID(),
    spec: { clientKeyId: api.clientKeyId, model: 'gpt-5.4', effort, question },
    accountIds: indices.map(index => api.ids[index]),
  })
  return api
}
