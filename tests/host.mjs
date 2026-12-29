// 只连接集成测试启动的回环宿主，不接受外部网关地址。
import assert from 'node:assert/strict'
import { createHash, randomUUID } from 'node:crypto'
import { readFile, readdir } from 'node:fs/promises'
import { basename, dirname } from 'node:path'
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

async function releaseLocation(kind, archive, version) {
  const repository = process.env.GITHUB_REPOSITORY
  const tag = process.env.GITHUB_REF_NAME
  const asset = basename(archive)
  assert.ok(repository)
  assert.equal(tag, 'v' + version)
  if (kind === 'url')
    return { kind, url: `https://github.com/${repository}/releases/download/${tag}/${asset}` }

  assert.equal(kind, 'github')
  const expected = (await readdir(dirname(archive))).filter(name => name.endsWith('.tar.gz'))
  expected.push('checksums.txt')
  for (const selected of [null, tag]) {
    const release = await call('/api/admin/plugins/releases/query', {
      query: { repository, tag: selected, allowPrerelease: false },
    })
    assert.equal(release.tag, tag)
    assert.equal(release.prerelease, false)
    assert.deepEqual(release.assets.map(a => a.name).sort(), expected.sort())
  }
  return { kind, repository, tag, asset, allow_prerelease: false }
}

async function addAccount(name, index) {
  await call('/api/admin/accounts/import', {
    provider: 'openai',
    data: {
      authentication_kind: 'api_key', name,
      base_url: `${upstream}/test-${index}/v1`,
      api_key: 'sk-mock-' + randomUUID(), protocol: 'responses', transport: 'http',
    },
  })
}

export async function extendCatalog() {
  const list = await call('/api/admin/accounts?page=1&pageSize=30&provider=openai')
  assert.deepEqual(list.items.map(a => a.name).sort(), [...names].sort(), '只为本次测试的六个模拟账号扩充目录')
  for (let i = names.length; i < 108; i++)
    await addAccount('分页测试-' + String(i).padStart(3, '0'), i)
}

async function fixtures(archive, source) {
  const list = await call('/api/admin/accounts?page=1&pageSize=30&provider=openai')
  assert.equal(list.items.length, 0, '仅允许在空白的临时宿主上写入测试数据')
  await call('/api/admin/client-keys/create', {
    name: '测评专用', groupIds: [], maxConcurrency: 0, requestsPerMinute: 0,
  })
  for (const [index, name] of names.entries())
    await addAccount(name, index)
  const bytes = await readFile(archive)
  const sha = createHash('sha256').update(bytes).digest('hex')
  const { version } = JSON.parse(await readFile(new URL('../plugin.json', import.meta.url), 'utf8'))
  const path = '/api/admin/plugins/artifacts'
  const location = source === 'upload' ? null : await releaseLocation(source, archive, version)
  const { metadata } = location
    ? await call(path + '/verify', { location })
    : await call(path + '/upload/verify', bytes, true)
  assert.equal(metadata.sha256, sha)
  assert.equal(metadata.pluginId, 'cpr.codex-iq')
  assert.equal(metadata.version, version)
  const result = location
    ? await call(path + '/install', { pluginId: metadata.pluginId, version, location: { ...location, sha256: sha } })
    : await call(path + '/upload?sha256=' + sha, bytes, true)
  assert.equal(result.artifact.source.kind, source)
  assert.equal(result.artifact.metadata.sha256, sha)
  assert.ok(result.artifact.acceptedAt)
  console.log(`✓ ${source} 安装 cpr.codex-iq ${version}，SHA-256 ${sha}`)
}

export async function connect(archive, source = 'upload') {
  assert.ok(process.env.IQ_TEST_ADMIN, '未设置测试宿主密码')
  await call('/api/auth/login', { mode: 'admin', password: process.env.IQ_TEST_ADMIN })
  if (archive)
    await fixtures(archive, source)
  const target = await eventually('管理页注册', async () => {
    const extensions = await call('/api/admin/plugins/extensions')
    return extensions.find(e => e.pages.some(p => p.id === 'codex-iq'))?.target
  })
  const instances = await call('/api/admin/plugins/instances')
  const instance = instances.find(item => item.id === target.instanceId)
  assert.ok(instance)
  assert.equal(instance.loadError, null)
  assert.equal(instance.compatibilityWarning, null)
  assert.equal(instance.runtime.status, 'running')
  assert.equal(instance.runtime.actualArtifactSha256, target.artifactSha256)
  const root = '/api/admin/plugins/extensions/' +
    [target.instanceId, target.artifactSha256, target.revision].join('/') + '/api/'
  const path = root + 'api/'
  const api = (name, data) => call(path + name, data)
  api.http = (name, data) => http(path + name, data)
  api.v2 = (name, data) => call(root + 'v2/' + name, data)
  api.v2.http = (name, data) => http(root + 'v2/' + name, data)
  api.monitor = (page) => {
    const requests = []
    page.on('request', (request) => {
      const url = new URL(request.url())
      if (url.pathname.startsWith(root))
        requests.push(url.pathname.slice(root.length))
    })
    return requests
  }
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
  api.setBlockedModels = (index, models) => call('/api/admin/accounts/batch-update', {
    accountIds: [api.ids[index]],
    modelAccess: { mode: models.length ? 'denylist' : 'all', models },
  })
  api.idle = () => eventually('队列完成', async () => {
    const state = await api('status')
    return !state.pending.length && !state.patrolActive && state
  }, 45000)
  api.batch = (question, indices, effort = 'auto') => ({
    nonce: randomUUID(),
    spec: { clientKeyId: api.clientKeyId, model: 'gpt-5.4', effort, question },
    accountIds: indices.map(index => api.ids[index]),
  })
  return api
}
