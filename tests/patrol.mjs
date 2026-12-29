// 只使用 tests/host.mjs 创建的本地模拟账号。定时测试在没有浏览器的情况下等待维护循环唤醒。
import assert from 'node:assert/strict'
import { eventually, mock } from './host.mjs'
import { verifyPatrolViews } from './management.mjs'

export async function verifyPatrol(api, checkTimer) {
  const overview = () => api('patrol')
  const plan = async id => (await overview()).plans.find(item => item.id === id)
  const members = id => api('patrol/accounts', { id })
  const post = data => api('patrol', data)
  const command = (item, action, extra) => ({ action, version: item.version, id: item.id, ...extra })
  const change = async (item, action, extra) => {
    await post(command(item, action, extra))
    return plan(item.id)
  }
  const reject = async (data, status = 409) => assert.equal((await api.http('patrol', data)).status, status)
  const done = id => eventually('巡检批次结束', async () => {
    const item = await plan(id)
    return item.last?.finishedAt && item
  }, 45000)
  const cfg = {
    name: '日常巡检',
    spec: api.batch('candy', [0]).spec,
    scope: { kind: 'selected', accountIds: api.ids.slice(0, 3) },
    schedule: { kind: 'interval', hours: 6 },
    // 让额度测试远离本地午夜，独立的定时测试再指定 UTC。
    offsetMinutes: (12 - new Date().getUTCHours()) * 60,
    consecutive: 2,
    minScore: 80,
    dailyLimit: 5,
  }
  const create = async config => plan((await post({ action: 'save', version: (await overview()).revision, config })).id)
  const before = await api.idle()
  assert.equal((await overview()).plans.length, 0)
  await api('control', { action: 'setConcurrency', concurrency: 1 })
  await mock({ reset: true, delay: 12, hold: [], wrong: 'test-0', fail: '', third: '', noUsage: false, openDelay: 0 })
  for (const invalid of [
    { scope: { kind: 'selected', accountIds: [api.ids[0], api.ids[0]] } },
    { scope: { kind: 'all', accountIds: [api.ids[0]] } },
    { dailyLimit: 0 }, { schedule: { kind: 'weekly', weekday: 8, minute: 0 } },
    { spec: { ...cfg.spec, question: 'fingerprint' }, dailyLimit: 2 },
  ]) {
    await reject({ action: 'save', version: 0, config: { ...cfg, ...invalid } }, 400)
  }
  let a = await create(cfg)
  assert.equal(a.enabled, false)
  assert.equal(a.nextAt, null)
  assert.equal(a.count, 3)
  assert.equal((await mock()).log.length, 0)
  const initial = command(a, 'run')
  await reject({ ...initial, accountId: api.ids[3] }, 400)
  await post(initial)
  await reject(initial)
  a = await done(a.id)
  assert.equal(a.used, 3)
  assert.equal(a.last.finished, 3)
  assert.equal((await members(a.id))[0].recent[0], 'watch')
  await change(a, 'run', { accountId: api.ids[0] })
  a = await done(a.id)
  assert.equal(a.last.alarms, 1)
  assert.equal((await overview()).history[0].health, 'degraded')
  await verifyPatrolViews(api, a, cfg)
  await mock({ wrong: '' })
  await change(a, 'run', { accountId: api.ids[0] })
  a = await done(a.id)
  assert.deepEqual((await members(a.id))[0].recent, ['recovered', 'degraded', 'watch'])
  assert.equal(a.used, 5)
  await reject(command(a, 'run'))
  const reportId = (await overview()).history[0].job.id
  assert.equal((await api('report', { id: reportId })).verdict.correct, true)
  assert.equal((await mock()).log.length, 5)
  const after = await api('status')
  assert.deepEqual(after.preferences, before.preferences)
  assert.deepEqual(after.history, before.history)
  a = await change(a, 'save', { config: { ...cfg, dailyLimit: 25, name: '修改名称' } })
  assert.equal(a.used, 5)
  assert.equal(a.config.name, '修改名称')
  assert.equal((await members(a.id))[0].recent[0], 'recovered')
  console.log('✓ 巡检默认关闭、版本防重、连续异常与恢复、复测占用额度、手动历史隔离')

  await mock({ reset: true, hold: ['test-0', 'test-1', 'test-2'] })
  await change(a, 'run')
  await eventually('巡检首项运行', async () => (await mock()).running === 1)
  a = await plan(a.id)
  await reject(command(a, 'delete'))
  await reject(command(a, 'run'))
  const current = await api('status')
  assert.equal(current.pending.length, 1)
  assert.equal(current.pending[0].patrolId, a.id)
  await api('submit', api.batch('candy', [5]))
  await mock({ hold: [] })
  a = await done(a.id)
  assert.equal((await mock()).log[1].name, 'test-5')
  assert.equal((await api.idle()).history[0].account.id, api.ids[5])
  await mock({ reset: true, hold: api.ids.map((_, i) => 'test-' + i) })
  await change(a, 'run')
  await eventually('等待停止巡检', async () => (await mock()).running === 1)
  a = await plan(a.id)
  await reject({ action: 'stop', id: a.id, batch: a.last.batch - 1 })
  await post({ action: 'stop', id: a.id, batch: a.last.batch })
  a = await done(a.id)
  assert.equal(a.last.cancelled, 3)
  await eventually('停止巡检后上游释放', async () => (await mock()).running === 0)
  assert.equal((await mock()).log.length, 1)
  await mock({ reset: true, hold: [] })
  await change(a, 'delete')
  assert.equal((await api('report', { id: reportId })).verdict.correct, true)
  console.log('✓ 手动测试优先、停止本轮丢弃未发出的任务、删除计划后保留归档')

  await api('control', { action: 'setConcurrency', concurrency: 2 })
  await mock({ reset: true, hold: ['test-0', 'test-1'] })
  const first = await create(cfg)
  const second = await create({
    ...cfg, name: '视觉检查', spec: api.batch('pompeii', [3]).spec,
    scope: { kind: 'selected', accountIds: api.ids.slice(3, 5) },
    consecutive: 1, minScore: 95,
  })
  await change(first, 'run')
  await eventually('首个计划占用两个名额', async () => (await mock()).running === 2)
  const waiting = await change(second, 'run')
  assert.equal(waiting.last.finishedAt, null)
  assert.equal(waiting.used, 0)
  assert.equal((await api('status')).pending.length, 2)
  await api('control', { action: 'pause' })
  await mock({ hold: [] })
  await eventually('仅待巡检账号留在暂停队列中', async () => {
    const s = await api('status')
    return s.paused && !s.pending.length && s.patrolActive
  })
  assert.equal((await mock()).log.length, 2)
  await api('submit', api.batch('candy', [2]))
  await api('control', { action: 'resume' })
  const p = await done(first.id)
  const q = await done(second.id)
  await api.idle()
  assert.equal(p.last.occupied, 1)
  assert.equal(p.used, 2)
  assert.equal(q.last.alarms, 2)
  assert.ok((await members(q.id)).every(m => m.recent[0] === 'lowScore'))
  const parallel = (await mock()).log
  assert.equal(Math.max(...parallel.map(e => e.running)), 2)
  assert.equal(parallel.length, 5)
  assert.equal(new Set(parallel.map(e => e.name)).size, 5)
  await change(p, 'delete')
  await change(q, 'delete')
  await api('control', { action: 'setConcurrency', concurrency: 1 })
  await mock({ reset: true })
  console.log('✓ 多计划共用并行数，暂停后仅余巡检候选仍可继续，手动接管不重复请求，庞贝按 F1 告警')

  await api.setBlockedModels(2, ['gpt-5.4'])
  const choices = () => api('accounts', { clientKeyId: cfg.spec.clientKeyId, model: cfg.spec.model })
  await eventually('模型权限已更新', async () => (await choices()).accounts.find(x => x.id === api.ids[2]).modelRestricted)
  let b = await create({ ...cfg, name: '动态名单', scope: { kind: 'all' }, dailyLimit: 2 })
  assert.equal(b.count, 5)
  await api.setBlockedModels(2, [])
  await eventually('新增可用账号', async () => (await choices()).accounts.find(x => x.id === api.ids[2]).allowed)
  await change(b, 'run')
  b = await done(b.id)
  assert.equal(b.count, 6)
  assert.equal(b.used, 2)
  assert.equal(b.last.limited, 4)
  assert.equal((await mock()).log.length, 2)
  await change(b, 'delete')

  await mock({ reset: true, hold: [] })
  let f = await create({ ...cfg, name: '指纹巡检', spec: { ...cfg.spec, question: 'fingerprint' } })
  await change(f, 'run')
  f = await done(f.id)
  assert.equal(f.used, 3)
  assert.equal(f.last.limited, 2)
  assert.equal((await mock()).log.length, 3)
  assert.equal((await members(f.id))[0].baseline, 'gpt-5.4')
  const fingerprintId = (await overview()).history[0].job.id
  await change(f, 'delete')
  const manual = await api('status')
  await api('clear', { revision: manual.revision })
  assert.equal((await api('report', { id: fingerprintId })).fingerprint.used, 3)
  console.log('✓ 动态账号范围、整组三轮的额度预留、手动清空不删除巡检报告')

  if (checkTimer) {
    await mock({ reset: true })
    const now = (await api('status')).now
    const target = Math.ceil((now + 6500) / 60000) * 60000
    const schedule = { kind: 'daily', minute: (target / 60000) % 1440 }
    let timer = await create({ ...cfg, offsetMinutes: 0, schedule, dailyLimit: 1 })
    timer = await change(timer, 'setEnabled', { enabled: true })
    assert.equal(timer.nextAt, target)
    assert.equal((await mock()).log.length, 0)
    // 等待上游看到请求。在此期间不轮询插件，证明调度不依赖管理页。
    await eventually('无管理页的定时巡检', async () => (await mock()).log.length === 1, 105000)
    timer = await done(timer.id)
    assert.equal(timer.last.finished, 1)
    assert.equal(timer.last.limited, 2)
    assert.ok(timer.last.startedAt >= target)
    assert.equal(timer.nextAt, target + 86400000)
    timer = await change(timer, 'setEnabled', { enabled: false })
    assert.equal(timer.nextAt, null)
    await change(timer, 'delete')
    console.log('✓ 不打开页面也能到点触发一次，按时区推进下一轮，暂停后不再调度')
  }
  await mock({ reset: true, wrong: '', hold: [] })
}
