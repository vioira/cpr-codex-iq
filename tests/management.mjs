// 与旧接口在同一真实宿主上对照，确保过渡期的脚本仍能看到相同数据。
import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { setTimeout as wait } from 'node:timers/promises'

export async function verifyWatch(api) {
  const v2 = api.v2
  const { epoch, versions, limits, ...initial } = await v2('bootstrap')
  assert.equal(limits.historyLimit, 100)
  assert.deepEqual(Object.keys(initial).sort(), ['now', 'preferences', 'revision'])
  const queue = await v2('queue')
  assert.equal(queue.pending.length, 3)
  assert.equal(queue.version, versions.queue)
  assert.equal(queue.history, undefined)
  assert.ok(queue.pending.every(j => !('slot' in j || 'summary' in j)))
  const cursor = { epoch, versions, clientId: randomUUID() }
  const progress = await v2('watch', { ...cursor, includeProgress: true, waitMs: 0 })
  assert.equal(progress.progress[0].id, queue.pending[0].id)
  const bytes = Buffer.byteLength(JSON.stringify(progress))
  assert.ok(bytes < 1024)
  const started = Date.now()
  const event = v2('watch', { ...cursor, waitMs: 10000 })
  await wait(120)
  await v2('queue/control', { action: 'pause' })
  const updated = await event
  assert.ok(Date.now() - started < 8000, '等待变更时不得阻塞写入')
  assert.deepEqual(Object.keys(updated).sort(), ['epoch', 'now', 'revision', 'versions'])
  assert.notEqual(updated.versions.queue, versions.queue)
  assert.deepEqual(updated.versions, { ...versions, queue: updated.versions.queue })
  assert.equal((await v2('queue')).paused, true)
  const next = { ...cursor, versions: updated.versions }
  const begin = Date.now()
  const idle = await v2('watch', { ...next, waitMs: 300 })
  assert.ok(Date.now() - begin >= 260, '无变更时应等待超时')
  assert.deepEqual(idle.versions, updated.versions)
  const restarted = await v2('watch', { ...next, epoch: 'outdated', waitMs: 1000 })
  assert.equal(restarted.epoch, epoch)
  assert.equal((await v2.http('watch', { ...next, clientId: '', waitMs: 0 })).status, 400)
  console.log(`✓ v2 等待期间写入即时唤醒，只改变队列版本，单路进度 ${bytes} 字节`)
}

export async function verifyHistory(api, state) {
  const v2 = api.v2
  const ids = items => items.map(j => j.id)
  const first = await v2('history/query', { pageSize: 3 })
  assert.equal(first.total, state.history.length)
  assert.equal(first.items.length, 3)
  assert.deepEqual(first.orderedIds, ids(state.history))
  assert.ok(first.items.every(j => !('slot' in j || 'report' in j)))
  const second = await v2('history/query', { page: 2, pageSize: 3 })
  assert.deepEqual(ids(second.items), ids(state.history.slice(3, 6)))
  const filter = { question: 'candy', status: 'completed', keyword: 'GPT-5.4' }
  const expected = state.history.filter(j => j.status === 'completed' && j.spec.question === 'candy'
    && [j.spec.model, j.observedModel].some(m => m?.includes('gpt-5.4')))
  const filtered = await v2('history/query', { ...filter, pageSize: 1 })
  assert.equal(filtered.completed, expected.length)
  assert.equal(filtered.failed, 0)
  assert.equal(filtered.count, first.total)
  assert.deepEqual(filtered.orderedIds, ids(expected))
  const copied = await v2('history/summary', { ...filter, version: filtered.version })
  assert.deepEqual(ids(copied.items), ids(expected))
  assert.equal((await v2.http('history/summary', { version: filtered.version + 1 })).status, 409)
  for (const invalid of [{ page: 0 }, { pageSize: 0 }, { pageSize: 51 }, { slot: 0 }])
    assert.equal((await v2.http('history/query', invalid)).status, 400)
  const { items } = await v2('accounts/summary', { question: 'candy', accountIds: api.ids })
  assert.equal(items.length, api.ids.length)
  for (const item of items) {
    const records = state.history.filter(j => j.spec.question === 'candy' && j.account.id === item.accountId)
    assert.deepEqual(ids(item.recent), ids(records.slice(0, 5)))
    assert.deepEqual(item.orderedIds, ids(records))
    assert.equal(item.patrol, null)
  }
  for (const accountIds of [[], [api.ids[0], api.ids[0]], Array.from({ length: 51 }, (_, i) => String(i))])
    assert.equal((await v2.http('accounts/summary', { accountIds, question: 'candy' })).status, 400)
  const id = first.items[0].id
  const detail = await v2('reports/detail', { id })
  assert.deepEqual(detail.job, first.items[0])
  assert.deepEqual(detail.report, await api('report', { id }))
  console.log('✓ v2 分页、筛选、跨页序号、复制摘要、账号最近五次与按需报告')
}

export async function verifyPatrolViews(api, plan, config) {
  const v2 = api.v2
  const board = await v2('patrol/plans')
  const card = board.plans.find(p => p.id === plan.id)
  assert.deepEqual(card.config.scope, { kind: 'selected' })
  assert.equal(board.stats.alarms, 1)
  assert.equal(board.history, undefined)
  assert.equal(card.members, undefined)
  assert.ok(board.resetAt > Date.now())
  const edit = await v2('patrol/plan', { id: plan.id })
  assert.deepEqual(edit.config.scope, config.scope)
  assert.equal(edit.members, undefined)
  const match = { planId: plan.id, alarms: true }
  const alarm = await v2('patrol/members', match)
  assert.equal(alarm.total, 1)
  assert.equal(alarm.items[0].member.account.id, api.ids[0])
  const member = await v2('patrol/members', { keyword: '白露' })
  assert.equal(member.items[0].member.account.id, api.ids[1])
  const archive = await v2('patrol/history', { planId: plan.id, accountId: api.ids[0], pageSize: 1 })
  assert.equal(archive.total, 2)
  assert.equal(archive.items.length, 1)
  assert.deepEqual(archive.orderedIds, alarm.items[0].orderedIds)
  const { job } = archive.items[0]
  assert.equal(job.slot, undefined)
  assert.equal((await v2('reports/detail', { id: job.id })).report.canRescore, false)
  const summary = await v2('accounts/summary', { accountIds: [api.ids[0]], question: 'candy' })
  assert.equal(summary.items[0].patrol.health, 'degraded')
  assert.equal(summary.alarms, 1)
  assert.equal((await v2.http('patrol/plans/delete', { action: 'run', id: plan.id, version: plan.version })).status, 400)
  console.log('✓ v2 巡检卡片省略名单，按需读取编辑配置、异常成员和独立历史')
}
