import type { Choice, Job, Spec } from '../src/types.ts'
import assert from 'node:assert/strict'
import test from 'node:test'
import { accountGroups, accountRestriction, availableSelection, historyByAccount, matchAccount, moveSelection, permitted, selectionRange, toggleSelection } from '../src/selection.ts'
import { svgSource } from '../src/svg.ts'

const ready: Choice = {
  id: 'account-1',
  name: '青岚',
  email: 'User@example.org',
  enabled: true,
  allowed: true,
  modelRestricted: false,
}

test('跨页选择按最初选中顺序去重，遵守队列容量', () => {
  const result = toggleSelection(['B', 'A'], ['A', 'C', 'D'], true, 3)
  assert.deepEqual(result, ['B', 'A', 'C'])
  assert.deepEqual(toggleSelection(result, ['C', 'A'], false, 0), ['B'])
})

test('刷新时移除已占用、禁用、无权或已消失的账号', () => {
  const accounts = [
    ready,
    { ...ready, id: '2', enabled: false },
    { ...ready, id: '3', allowed: false },
    { ...ready, id: '4' },
  ]
  const occupied = new Map([
    [
      '4',
      { status: 'cancelling' } as Job,
    ],
  ])
  assert.deepEqual(availableSelection(['3', '4', '2', ready.id, '5'], accounts, occupied), [ready.id])
})

test('账号、密钥和模型限制分别提示，宿主恢复授权后可立即勾选', () => {
  const denied = { ...ready, allowed: false }
  const blocked = { ...denied, modelRestricted: true }
  const disabled = { ...blocked, enabled: false }
  const idle = new Map<string, Job>()
  assert.equal(accountRestriction(disabled)?.label, '已停用')
  assert.equal(accountRestriction(denied)?.label, '密钥受限')
  assert.equal(accountRestriction(blocked)?.label, '模型受限')
  for (const account of [disabled, denied, blocked])
    assert.equal(permitted(account, idle), false)
  assert.equal(accountRestriction(ready), undefined)
  assert.equal(permitted(ready, idle), true)
})

test('支持名称、邮箱和账号标识搜索', () => {
  for (const text of ['岚', 'USER@EXAMPLE', ' account-1 ', ''])
    assert.ok(matchAccount(ready, text))
  assert.equal(matchAccount({ ...ready, email: null }, 'user'), false)
})

test('筛选数量基于搜索结果，停用和无权账号不能连选，取消中的账号仍计入占用', () => {
  const accounts = [
    ready,
    { ...ready, id: '2', enabled: false },
    { ...ready, id: '3', allowed: false },
    { ...ready, id: '4' },
    { ...ready, id: '5' },
    { ...ready, id: '6', email: null },
  ]
  const groups = accountGroups(accounts, 'USER@', new Map([
    [
      '4',
      { status: 'cancelling' } as Job,
    ],
  ]), new Map([
    ['5', 1],
    ['6', 2],
  ]))
  assert.equal(groups.all.length, 5)
  assert.deepEqual(groups.occupied.map(a => a.id), ['4'])
  assert.deepEqual(groups.selected.map(a => a.id), ['5'])
  const available = groups.available.map(a => a.id)
  assert.deepEqual(available, [ready.id, '5'])
  assert.deepEqual(selectionRange(available, '5', ready.id), ['5', ready.id])
})

test('Shift 跨页连选支持正向、反向和取消，保留原顺序并遵守剩余容量', () => {
  const ids = Array.from({ length: 103 }, (_, i) => String(i + 1))
  assert.deepEqual(selectionRange(ids, '49', '52'), ['49', '50', '51', '52'])
  const reversed = selectionRange(ids, '52', '49')
  assert.deepEqual(reversed, ['52', '51', '50', '49'])
  const result = toggleSelection(['3', '50', '52'], reversed, true, 4)
  assert.deepEqual(result, ['3', '50', '52', '51'])
  assert.deepEqual(toggleSelection(result, reversed, false, 4), ['3'])
  assert.deepEqual(selectionRange(ids, undefined, '51'), ['51'])
  assert.deepEqual(selectionRange(ids, '已占用', '51'), ['51'])
  assert.deepEqual(selectionRange(ids, '50', '已占用'), [])
})

test('调整启动顺序不影响原选择，新增和刷新仍保持调整后的顺序', () => {
  const before = ['B', 'C', 'A']
  const moved = moveSelection(before, 'A', -1)
  assert.deepEqual(moved, ['B', 'A', 'C'])
  assert.deepEqual(before, ['B', 'C', 'A'])
  assert.deepEqual(moveSelection(moved, 'B', 1), ['A', 'B', 'C'])
  assert.equal(moveSelection(moved, 'B', -1), moved)
  assert.equal(moveSelection(moved, 'C', 1), moved)
  assert.equal(moveSelection(moved, 'gone', 1), moved)
  const extended = toggleSelection(moved, ['A', 'D', 'E'], true, 4)
  assert.deepEqual(extended, ['B', 'A', 'C', 'D'])
  const choices = ['A', 'B', 'D'].map(id => ({ ...ready, id }))
  assert.deepEqual(availableSelection(extended, choices, new Map()), ['B', 'A', 'D'])
})

const spec: Spec = {
  question: 'candy',
  rp040: false,
  model: 'model-a',
  effort: 'high',
  clientKeyId: 'key-a',
}

test('按账号 ID 分组，最近结果和同配置记录保持归档顺序，失败也可回看', () => {
  const latest = {
    id: 1,
    account: { id: 'first', name: '重名' },
    status: 'failed',
    spec,
  } as Job
  const other = {
    id: 2,
    account: { id: 'second', name: '重名' },
    spec,
  } as Job
  const map = historyByAccount([
    latest,
    other,
    { ...latest, id: 3, status: 'completed' },
  ], spec)
  assert.equal(map.size, 2)
  assert.equal(map.get('first')?.matching[0], latest)
  assert.deepEqual(map.get('first')?.matching.map(j => j.id), [1, 3])
  assert.equal(map.get('second')?.all[0], other)
  assert.equal(historyByAccount([], spec).size, 0)
})

test('主表合并不同密钥的运行结果，切换到未使用过的密钥也保持归档顺序', () => {
  const latest = {
    id: 2,
    account: ready,
    spec: { ...spec, clientKeyId: 'key-b' },
  } as Job
  const history = [
    latest,
    { ...latest, id: 1, spec },
  ]
  for (const clientKeyId of ['key-a', 'key-b', 'key-c']) {
    const group = historyByAccount(history, { ...spec, clientKeyId }).get(ready.id)
    assert.deepEqual(group?.matching, history)
  }
})

test('主表按题目、模型、推理强度与庞贝题图联动，展开后保留其他配置', () => {
  const changes: Partial<Spec>[] = [
    { question: 'pelican' },
    { model: 'model-b' },
    { effort: 'xhigh' },
    { question: 'pompeii', rp040: true },
    { question: 'pompeii' },
    { question: 'fingerprint' },
    {},
  ]
  const history = changes.map((change, id) => ({
    id,
    account: ready,
    spec: {
      ...spec,
      ...change,
    },
  } as Job))
  for (const job of history) {
    const group = historyByAccount(history, job.spec).get(ready.id)
    assert.deepEqual(group?.all, history)
    assert.deepEqual(group?.matching, [job])
  }
  assert.deepEqual(historyByAccount(history, { ...spec, effort: 'auto' }).get(ready.id)?.matching, [])
})

test('SVG 可使用本地渐变和引用', () => {
  const svg = '<svg><path id="a" fill="url(#b)"/><use href="#a"/></svg>'
  assert.equal(svgSource(`\n\`\`\`svg\n${svg}\n\`\`\``), svg)
})

test('SVG 预览拒绝脚本、事件、外部引用和非图片节点', () => {
  for (const bad of [
    '<script/>',
    '<foreignObject/>',
    '<image/>',
    '<use href="https://example.org"/>',
    '<rect onload="alert(1)"/>',
    '<style>@import "other"</style>',
  ])
    assert.equal(svgSource(`<svg>${bad}</svg>`), '')
  assert.equal(svgSource('<svg><path/>'), '')
})
