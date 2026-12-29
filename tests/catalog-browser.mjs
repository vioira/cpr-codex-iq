// 在一次性集成宿主的最后一个场景扩容，目录顺序沿用宿主返回的游标。
import assert from 'node:assert/strict'
import { chromium } from 'playwright-core'
import { connect, eventually, extendCatalog, origin } from './host.mjs'

const api = await connect()
await extendCatalog()
const model = { clientKeyId: api.clientKeyId, model: 'gpt-5.4' }
const first = await api.v2('accounts/query', model)
assert.equal(first.accounts.length, 100)
assert.ok(first.nextCursor)
const rest = await api.v2('accounts/query', { ...model, cursor: first.nextCursor })
assert.equal(rest.accounts.length, 8)
const target = rest.accounts.find(a => a.allowed && a.enabled)
assert.ok(target)
const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/google-chrome' })
const page = await browser.newPage({ locale: 'zh-CN', viewport: { width: 1440, height: 970 } })
await page.context().addCookies(api.cookies)
page.setDefaultTimeout(15000)
const calls = api.monitor(page)
const directoryReads = () => calls.filter(p => p === 'v2/accounts/query').length
const summaries = []
page.on('request', (request) => {
  if (request.url().endsWith('/api/v2/accounts/summary'))
    summaries.push(request.postDataJSON().accountIds)
})
const ui = page.frameLocator('iframe')
const rows = ui.locator('.account-row')
const row = rows.filter({ hasText: target.name })
const next = ui.getByRole('button', { name: '下一页', exact: true })

try {
  await page.goto(origin + api.route, { waitUntil: 'domcontentloaded' })
  await eventually('只读取首屏的 50 个账号摘要', () => summaries.length > 0)
  assert.equal(directoryReads(), 1)
  assert.deepEqual(summaries[0], first.accounts.slice(0, 50).map(a => a.id))
  assert.equal(await rows.count(), 50)
  await next.click()
  await eventually('第二页复用已加载目录', () => summaries.length === 2)
  assert.equal(directoryReads(), 1)
  assert.deepEqual(summaries[1], first.accounts.slice(50).map(a => a.id))
  await next.click()
  await row.waitFor()
  await eventually('第三页只读取剩余 8 个账号摘要', () => summaries.length === 3)
  assert.equal(directoryReads(), 2)
  assert.deepEqual(summaries[2], rest.accounts.map(a => a.id))
  await row.click()
  await ui.getByRole('button', { name: '刷新密钥、模型和账号' }).click()
  await eventually('刷新时补齐已选账号所在的后续页', () => directoryReads() === 4)
  await ui.getByRole('group', { name: '筛选账号' }).getByRole('button', { name: /^已选/ }).click()
  await row.locator('input:checked').waitFor({ state: 'attached' })

  await page.reload({ waitUntil: 'domcontentloaded' })
  await rows.first().waitFor()
  assert.equal(directoryReads(), 5)
  await ui.getByPlaceholder('搜索账号或邮箱').fill(target.name)
  await row.waitFor()
  assert.equal(directoryReads(), 6)
  assert.equal(await rows.count(), 1)
  assert.ok(summaries.every(ids => ids.length <= 50))
  assert.deepEqual(calls.filter(p => !p.startsWith('v2/')), [])
  console.log('✓ 108 个账号按宿主游标续读，摘要按 50、50、8 分页，跨页勾选和全局搜索可用')
}
finally {
  await browser.close()
}
