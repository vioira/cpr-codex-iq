// 在空白的官方宿主上安装真实的 tar.gz，所有模型请求都发往 mock-upstream.mjs。
import assert from 'node:assert/strict'
import { connect, eventually, mock } from './host.mjs'

const api = await connect(process.argv[2], process.argv[3])
const state = await api.idle()
const defaultConfig = { reset: true, third: '', delay: 90, openDelay: 0, wrong: '', fail: '', noUsage: false }
const configure = patch => mock({ ...defaultConfig, ...patch })
const submit = data => api('submit', data)
const conflict = async (payload) => {
  const out = await api.http('submit', payload)
  assert.equal(out.status, 409)
}

const invalid = await api.http('submit', api.batch('candy', [0, 0]))
assert.equal(invalid.status, 400)
assert.equal((await api.http('submit', {
  ...api.batch('pelican', [0]),
  accountIds: ['unknown'],
})).status, 409)

await configure({ delay: 160, wrong: 'test-2' })
const request = api.batch('candy', [2, 0, 1], 'high')
const accepted = await Promise.all([submit(request), submit(request)])
assert.equal(accepted[0].batch, accepted[1].batch)
assert.deepEqual(accepted.map(r => r.duplicate).sort(), [false, true])
await eventually('首个账号正在执行', async () => (await mock()).running === 1)
await api('control', { action: 'pause' })
assert.equal((await api.http('control', { action: 'cancelAll', revision: state.revision })).status, 409)
await conflict(api.batch('pelican', [2]))
await conflict(api.batch('fingerprint', [4, 1]))
const paused = await eventually('暂停后不启动下一个账号', async () => {
  const current = await api('status')
  return current.paused && current.pending.length === 2 && current
})
assert.ok(paused.pending.every(j => j.status === 'queued'))
assert.equal(paused.history[0].summary, '错误 · 22 颗')
assert.equal((await mock()).log.length, 1)
await api('control', { action: 'resume' })
const done = await api.idle()
const firstLog = (await mock()).log
assert.deepEqual(firstLog.map(item => item.name), ['test-2', 'test-0', 'test-1'])
assert.ok(firstLog.every(entry => entry.running === 1 && entry.model === 'gpt-5.4' && entry.effort === 'high'))
assert.equal(done.history[0].tokens.output, 486)
assert.equal(done.history[0].summary, '正确 · 21 颗')
assert.equal((await submit(request)).duplicate, true)
console.log('✓ 账号顺序、模型、强度、幂等提交、跨题互斥与暂停')

await configure({ delay: 60 })
await submit(api.batch('fingerprint', [3, 4]))
await submit(api.batch('pelican', [0]))
await submit(api.batch('pompeii', [1]))
const mixed = await api.idle()
const log = (await mock()).log
assert.deepEqual(log.map(i => i.name), ['test-3', 'test-3', 'test-3', 'test-4', 'test-4', 'test-4', 'test-0', 'test-1'])
assert.ok(log.every(i => i.running === 1 && i.effort === undefined))
assert.equal(log.filter(i => i.image).length, 1)
assert.ok(log.at(-1).image)
const report = j => api('report', { id: j.id })
const fp = await report(mixed.history[2])
assert.equal(fp.verdict.kind, 'fingerprint')
assert.equal(new Set(fp.samples.map(s => s.expectedCount)).size, 3)
assert.ok(fp.samples.every(s => s.expectedCount >= 292 && s.expectedCount <= 332 && s.prompt.includes(s.expectedCount)))
assert.equal(fp.fingerprint.decision, 'scored')
assert.equal(fp.fingerprint.results[0].model, 'gpt-5.4')
assert.equal(fp.fingerprint.used, 3)
assert.deepEqual(fp.fingerprint.counts, [218, 233, 247])
assert.equal(new Set(fp.samples.map(s => s.requestId)).size, 3)
assert.equal(mixed.history[2].tokens.input, 3 * 194)
assert.equal((await report(mixed.history[1])).verdict.kind, 'pelican')
const puzzle = await report(mixed.history[0])
assert.equal(puzzle.verdict.score, 93.75)
assert.deepEqual(puzzle.verdict.extra, ['AB'])
assert.deepEqual(puzzle.verdict.missing, ['FI'])
console.log('✓ 指纹整组串行、SVG、真实图片输入、庞贝 F1 和自动强度')

await configure({ delay: 8, third: 'long' })
await submit(api.batch('fingerprint', [0]))
const longJob = (await api.idle()).history[0]
const longReport = await report(longJob)
assert.equal(longJob.status, 'completed')
assert.equal(longJob.tokens.output, 3 * 486)
assert.equal(longReport.samples[2].truncated, true)
assert.equal(longReport.samples[2].text.length, 48 * 1024)
assert.equal(longReport.fingerprint.decision, 'scored')
assert.deepEqual((await mock()).log.map(entry => entry.aborted), [false, false, false])
console.log('✓ 第三轮正文超过保存上限，完整读取响应流和用量，未主动取消')

await configure({ delay: 10, third: 'fail' })
await submit(api.batch('fingerprint', [1]))
const partialJob = (await api.idle()).history[0]
assert.equal(partialJob.status, 'failed')
assert.match(partialJob.summary, /第 3 轮/)
const partial = (await report(partialJob)).fingerprint
assert.equal(partial.decision, 'partial')
assert.equal(partial.used, 2)
assert.ok(partial.results.every(r => r.probability === null))
assert.equal((await mock()).log.length, 3)
console.log('✓ 第三轮上游失败，保留前两轮排名，不重复计费或显示概率')

await configure({ delay: 350 })
const batch = await submit(api.batch('fingerprint', [0, 1, 2]))
await eventually('可以停止的模型响应流', async () => (await api('status')).progress?.chars > 0)
await submit(api.batch('candy', [3]))
await api('control', { action: 'cancelBatch', batch: batch.batch })
const stopped = await api.idle()
assert.equal(stopped.history[0].account.id, api.ids[3])
assert.equal(stopped.history[0].status, 'completed')
assert.ok(stopped.history.slice(1, 4).every(j => j.status === 'cancelled'))
const stopLog = (await mock()).log
assert.deepEqual(stopLog.map(i => i.name), ['test-0', 'test-3'])
assert.ok(stopLog.every(i => i.running === 1))
console.log('✓ 停止正在执行的批次，释放锁并保留下一个批次')

await configure({ fail: 'test-5', noUsage: true })
await submit(api.batch('candy', [5, 4]))
const failed = await api.idle()
assert.equal(failed.history[1].status, 'failed')
assert.equal(failed.history[0].status, 'completed')
assert.equal(failed.history[0].tokens.output, null)
assert.ok(!JSON.stringify(failed).includes('sk-mock-'))
assert.equal((await api.http('clear', { revision: state.revision })).status, 409)
if (process.argv[2]) {
  await api('clear', { revision: failed.revision })
  assert.equal((await api.idle()).history.length, 0)
  assert.equal((await api.http('report', { id: failed.history[0].id })).status, 404)
}
await configure({})
console.log('✓ 失败隔离、缺失用量及历史版本保护')
