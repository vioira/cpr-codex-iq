import type { Choice, Job } from '../src/types.ts'
import assert from 'node:assert/strict'
import test from 'node:test'
import { availableSelection, matchAccount, toggleSelection } from '../src/selection.ts'
import { svgSource } from '../src/svg.ts'

const ready: Choice = {
  id: 'account-1',
  name: '青岚',
  email: 'User@example.org',
  enabled: true,
  allowed: true,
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

test('支持名称、邮箱和账号标识搜索', () => {
  for (const text of ['岚', 'USER@EXAMPLE', ' account-1 ', ''])
    assert.ok(matchAccount(ready, text))
  assert.equal(matchAccount({ ...ready, email: null }, 'user'), false)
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
