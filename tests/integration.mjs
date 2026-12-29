// 在空白的官方宿主上安装真实的 tar.gz，所有模型请求都发往 mock-upstream.mjs。
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { connect, eventually, mock } from './host.mjs'
import { verifyHistory, verifyWatch } from './management.mjs'
import { verifyPatrol } from './patrol.mjs'

const api = await connect(process.argv[2], process.argv[3])
const state = await api.idle()
const defaultConfig = { reset: true, third: '', delay: 90, openDelay: 0, wrong: '', fail: '', noUsage: false, hold: [] }
const configure = patch => mock({ ...defaultConfig, ...patch })
const submit = data => api('submit', data)
const setConcurrency = concurrency => api('control', { action: 'setConcurrency', concurrency })
const conflict = async (payload) => {
  const out = await api.http('submit', payload)
  assert.equal(out.status, 409)
}

const invalid = await api.http('submit', api.batch('candy', [0, 0]))
assert.equal(invalid.status, 400)
assert.equal(state.concurrency, 1)
assert.equal(state.maxConcurrency, 5)
assert.equal(state.roundLimitMinutes, 30)
for (const concurrency of [0, -1, 6, 1.5, '3', null])
  assert.equal((await api.http('control', { action: 'setConcurrency', concurrency })).status, 400)
assert.equal((await api.http('submit', {
  ...api.batch('pelican', [0]),
  accountIds: ['unknown'],
})).status, 409)

// 第一次执行冻结密钥权限时，另一个账号受限。后续恢复后应能沿用同一密钥。
const checkAccount = async () => {
  const { accounts } = await api('accounts', { clientKeyId: api.clientKeyId, model: 'gpt-5.4' })
  return accounts.find(a => a.id === api.ids[3])
}
await api.setBlockedModels(3, ['gpt-5.4'])
await eventually('账号模型限制生效', async () => (await checkAccount()).modelRestricted)
await conflict(api.batch('fingerprint', [3]))
const denied = api.batch('fingerprint', [3])
assert.equal((await api.v2.http('queue/submit', denied)).status, 409)
const access = await api.v2('accounts/access', {
  clientKeyId: api.clientKeyId, model: denied.spec.model, accountIds: denied.accountIds,
})
assert.equal(access[0].modelRestricted, true)

await configure({ delay: 40, hold: ['test-2'], wrong: 'test-2' })
const request = api.batch('candy', [2, 0, 1], 'high')
const accepted = await Promise.all([submit(request), submit(request)])
assert.equal(accepted[0].batch, accepted[1].batch)
assert.deepEqual(accepted.map(r => r.duplicate).sort(), [false, true])
await eventually('首个账号正在执行', async () => (await mock()).running === 1)
await verifyWatch(api)
await mock({ hold: [] })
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

await api.setBlockedModels(3, [])
await eventually('账号模型授权恢复', async () => (await checkAccount()).allowed)
await configure({ delay: 60 })
await submit(api.batch('fingerprint', [3, 4]))
await submit(api.batch('pelican', [0]))
await submit(api.batch('pompeii', [1]))
const mixed = await api.idle()
const log = (await mock()).log
assert.deepEqual(log.map(i => i.name), ['test-3', 'test-3', 'test-3', 'test-4', 'test-4', 'test-4', 'test-0', 'test-1'])
assert.equal(mixed.history[3].status, 'completed')
console.log('✓ 同一密钥恢复模型授权后按原顺序执行，旧权限不阻塞新任务或触发重发')
assert.ok(log.every(i => i.running === 1 && i.effort === undefined))
assert.equal(log.filter(i => i.imageSha256).length, 1)
assert.equal(log.at(-1).imageSha256, createHash('sha256').update(new Uint8Array(await api('puzzle'))).digest('hex'))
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

await configure({ delay: 20, hold: ['test-1'] })
await submit(api.batch('candy', [1, 3]))
await eventually('撤权前首项已开始', async () => (await mock()).running === 1)
await api.setBlockedModels(3, ['gpt-5.4'])
await eventually('排队期间撤销模型授权', async () => (await checkAccount()).modelRestricted)
await mock({ hold: [] })
const revoked = await api.idle()
assert.equal(revoked.history[0].account.id, api.ids[3])
assert.equal(revoked.history[0].status, 'failed')
assert.equal(revoked.history[0].slot, null)
assert.equal(revoked.history[1].status, 'completed')
assert.deepEqual((await mock()).log.map(item => item.name), ['test-1'])
await api.setBlockedModels(3, [])
await eventually('重新开放模型', async () => (await checkAccount()).allowed)
await submit(api.batch('candy', [3]))
assert.equal((await api.idle()).history[0].status, 'completed')
assert.deepEqual((await mock()).log.map(item => item.name), ['test-1', 'test-3'])
console.log('✓ 排队期间撤销授权不会发出模型请求，恢复后正常执行一次')

const rp040Hash = '7d5e430b74c371bf1e8c221c6e8080a0e7b486d0567ff012486e27ecf83e3c44'
assert.equal(createHash('sha256').update(new Uint8Array(await api('rp040'))).digest('hex'), rp040Hash)
await configure({ delay: 20, hold: ['test-3'] })
const rp040 = api.batch('pompeii', [3, 4])
rp040.spec.rp040 = true
await submit(rp040)
await eventually('首个 RP040 请求已发送', async () => (await mock()).running === 1)
await api('control', { action: 'pause' })
await mock({ hold: [] })
await eventually('第二个 RP040 任务保持排队', async () => {
  const current = await api('status')
  return current.paused && current.pending.length === 1 && current.pending[0].status === 'queued' && current.pending[0].spec.rp040
})
await api('control', { action: 'resume' })
const rp040State = await api.idle()
assert.equal(rp040State.preferences.rp040, true)
assert.deepEqual((await mock()).log.map(i => i.imageSha256), [rp040Hash, rp040Hash])
const rp040Report = await report(rp040State.history[0])
assert.equal(rp040Report.verdict.score, 100)
assert.deepEqual(rp040Report.verdict.ignored, ['CD', 'DF', 'EI'])
console.log('✓ RP040 v3 无需上传，预览与模型收到的题图摘要一致，三对争议边不计入评分')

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

for (const third of ['lateInvalid', 'fullInvalid', 'doneInvalid', 'partialInvalid', 'rejected', 'incomplete', 'failedEvent']) {
  await configure({ delay: 20, third })
  const request = api.batch('fingerprint', [0], 'xhigh')
  request.spec.model = 'gpt-6.3-astra'
  await submit(request)
  const state = await api.idle()
  const job = state.history[0]
  const saved = await report(job)
  const recovered = ['lateInvalid', 'fullInvalid', 'doneInvalid'].includes(third)
  assert.equal(job.status, recovered ? 'completed' : 'failed', third)
  assert.equal(saved.fingerprint.used, recovered ? 3 : 2)
  assert.equal(saved.samples.length, 3)
  assert.equal(!!saved.samples[2].recovered, recovered)
  assert.equal(saved.canRescore, false)
  assert.equal((await api.http('rescore', { id: job.id })).status, 409)
  assert.equal(job.tokens.output, null)
  assert.equal(state.progress.length, 0)
  if (recovered) {
    assert.equal(saved.verdict.kind, 'fingerprint')
    assert.equal(saved.fingerprint.counts[2], third === 'doneInvalid' ? 247 : saved.samples[2].expectedCount)
    assert.equal(saved.fingerprint.decision, 'scored')
    assert.match(job.summary, /^指纹推测/)
  } else {
    assert.match(job.summary, /第 3 轮/)
    if (third === 'partialInvalid')
      assert.ok(job.summary.includes(`247 / ${saved.samples[2].expectedCount}`))
    assert.equal(saved.verdict, null)
    assert.equal(saved.fingerprint.decision, 'partial')
  }
  const choices = await api('accounts', { clientKeyId: api.clientKeyId, model: request.spec.model })
  assert.ok(choices.accounts.find(a => a.id === api.ids[0]).allowed)
  assert.deepEqual((await mock()).log.map(entry => entry.round), [1, 2, 3])
}
console.log('✓ 指纹收尾异常只恢复完整采样，半轮、明确失败和截断不计分，账号可继续选择')

await configure({ delay: 350 })
const batch = await submit(api.batch('fingerprint', [0, 1, 2]))
await eventually('可以停止的模型响应流', async () => (await api('status')).progress.some(p => p.chars > 0))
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

const names = api.ids.map((_, index) => 'test-' + index)
async function active(indices) {
  const ids = indices.map(i => api.ids[i])
  return eventually('并行账号进度 ' + indices.join(','), async () => {
    const current = await api('status')
    const running = current.pending.filter(j => j.status === 'running')
    return running.length === ids.length && current.progress.length === ids.length
      && running.every((j, i) => j.account.id === ids[i] && current.progress.some(p => p.id === j.id && p.chars > 0))
      && current
  })
}

await configure({ delay: 25, hold: names, wrong: 'test-1' })
await setConcurrency(2)
const parallel = await submit(api.batch('candy', [0, 1, 2, 3, 4, 5]))
await active([0, 1])
assert.equal((await mock()).running, 2)
await conflict(api.batch('pelican', [1]))
await mock({ hold: names.filter(name => name !== 'test-1') })
const refilled = await active([0, 2])
assert.equal(refilled.history[0].account.id, api.ids[1])
assert.equal(refilled.history[0].summary, '错误 · 22 颗')
await setConcurrency(5)
await active([0, 2, 3, 4, 5])
assert.equal((await mock()).running, 5)
await setConcurrency(1)
await mock({ hold: ['test-0'] })
await eventually('降低并行数后已启动的测试继续完成', async () => (await api('status')).pending.length === 1)
await submit(api.batch('pelican', [1]))
const reduced = await active([0])
assert.equal(reduced.pending[1].status, 'queued')
await mock({ hold: [] })
const results = (await api.idle()).history.filter(j => j.batch === parallel.batch)
assert.equal(results.length, 6)
assert.ok(results.every(j => j.status === 'completed'))
assert.equal(new Set(results.map(j => j.slot)).size, 6)
for (const job of results) {
  const detail = await report(job)
  assert.equal(detail.id, job.id)
  assert.equal(detail.verdict.answer, job.account.id === api.ids[1] ? 22 : 21)
}
assert.equal((await mock()).log.at(-1).running, 1)
console.log('✓ 运行中调整并行数、乱序完成、自动补位、五路并行及报告归属')

await configure({ delay: 20, hold: ['test-0', 'test-1'], fail: 'test-2' })
await setConcurrency(2)
const samples = await submit(api.batch('fingerprint', [0, 1, 2]))
await active([0, 1])
const following = await submit(api.batch('candy', [3]))
await mock({ hold: ['test-0'] })
const continued = await eventually('一个账号等待时，另一账号完成采样并继续补位', async () => {
  const current = await api('status')
  return current.history[0]?.batch === following.batch && current
})
assert.equal(continued.progress[0].round, 1)
assert.equal(continued.history[0].status, 'completed')
assert.equal(continued.history[1].status, 'failed')
assert.equal(continued.history[1].account.id, api.ids[2])
await mock({ hold: [] })
const sampled = (await api.idle()).history.filter(j => j.batch === samples.batch && j.status === 'completed')
assert.deepEqual(sampled.map(j => j.account.id), [api.ids[0], api.ids[1]])
const rounds = await Promise.all(sampled.map(report))
assert.ok(rounds.every(r => r.fingerprint.used === 3))
assert.equal(new Set(rounds.flatMap(r => r.samples.map(s => s.requestId))).size, 6)
const interleaved = (await mock()).log
assert.ok(interleaved.every(entry => entry.running <= 2))
for (const name of ['test-0', 'test-1'])
  assert.deepEqual(interleaved.filter(i => i.name === name).map(i => i.round), [1, 2, 3])
console.log('✓ 指纹检测按账号并行、每个账号独立采样三轮，单项失败后继续补位')

await configure({ delay: 25, hold: names })
await setConcurrency(3)
const firstBatch = await submit(api.batch('fingerprint', [0, 1]))
await submit(api.batch('candy', [2, 3, 4, 5]))
const three = await active([0, 1, 2])
await api('control', { action: 'pause' })
await api('control', { action: 'cancelBatch', batch: firstBatch.batch })
await active([2])
await api('control', { action: 'cancel', id: three.pending[2].id })
const waiting = await eventually('仅剩暂停的队列', async () => {
  const current = await api('status')
  return current.paused && current.pending.length === 3 && current.pending.every(j => j.status === 'queued') && current
})
assert.ok(waiting.history.slice(0, 3).every(j => j.status === 'cancelled'))
assert.equal((await mock()).log.length, 3)
await api('control', { action: 'resume' })
const resumed = await active([3, 4, 5])
await api('control', { action: 'cancelAll', revision: resumed.revision })
const cancelled = await api.idle()
assert.ok(cancelled.history.slice(0, 6).every(j => j.status === 'cancelled'))
await eventually('所有上游请求已关闭', async () => (await mock()).running === 0)
assert.equal((await mock()).log.length, 6)
await setConcurrency(1)
console.log('✓ 并行时暂停、停止指定批次、单独停止和停止全部互不串扰')

await configure({ fail: 'test-5', noUsage: true })
await submit(api.batch('candy', [5, 4]))
const failed = await api.idle()
assert.equal(failed.history[1].status, 'failed')
assert.equal(failed.history[0].status, 'completed')
assert.equal(failed.history[0].tokens.output, null)
assert.ok(!JSON.stringify(failed).includes('sk-mock-'))
assert.equal((await api.http('clear', { revision: state.revision })).status, 409)
if (process.argv[2]) {
  await verifyHistory(api, failed)
  await api.v2('history/clear', { revision: failed.revision })
  assert.equal((await api.idle()).history.length, 0)
  assert.equal((await api.http('report', { id: failed.history[0].id })).status, 404)
}
await configure({})
console.log('✓ 失败隔离、缺失用量及历史版本保护')
if (process.argv[2])
  await verifyPatrol(api, process.argv[3] === 'upload')
