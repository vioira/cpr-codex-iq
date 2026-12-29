// 真实管理桥和浏览器请求。无头模式下用 visibilitychange 模拟切页，最后人为断开一次长等待。
import assert from 'node:assert/strict'
import { setTimeout as wait } from 'node:timers/promises'
import { chromium } from 'playwright-core'
import { connect, eventually, origin } from './host.mjs'

const api = await connect()
const initial = await api.idle()
const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/google-chrome' })
const page = await browser.newPage({ locale: 'zh-CN', viewport: { width: 1440, height: 970 } })
await page.context().addCookies(api.cookies)
const requests = api.monitor(page)
const watch = []
const errors = []
page.on('pageerror', e => errors.push(e.message))
page.on('request', (r) => {
  if (r.url().endsWith('/api/v2/watch'))
    watch.push({ at: Date.now(), waitMs: r.postDataJSON().waitMs })
})
const ui = page.frameLocator('iframe')
const radio = n => ui.getByRole('radiogroup', { name: '队列并行数' })
  .getByRole('radio', { name: String(n), exact: true })
const count = name => requests.filter(p => p === 'v2/' + name).length
const visibility = hidden => ui.locator('#app').evaluate((el, value) => {
  const doc = el.ownerDocument
  Object.defineProperty(doc, 'hidden', { value, configurable: true })
  doc.dispatchEvent(new Event('visibilitychange'))
}, hidden)
const change = concurrency => api.v2('queue/control', { action: 'setConcurrency', concurrency })
try {
  await page.goto(origin + api.route, { waitUntil: 'domcontentloaded' })
  await ui.locator('.account-row').first().waitFor()
  await eventually('长等待超时后只续订一次', () => watch.length >= 2, 35000)
  const interval = watch[1].at - watch[0].at
  assert.ok(interval >= 24000 && interval < 34000, '空闲间隔异常 ' + interval)
  assert.deepEqual(watch.map(item => item.waitMs), [25000, 25000])
  assert.equal(count('queue'), 1)
  assert.equal(count('accounts/summary'), 1)
  assert.ok(!requests.some(p => /^v2\/(history|reports|patrol)\//.test(p)))
  console.log(`✓ 空闲续订间隔 ${interval} 毫秒，无重复队列、账号摘要、历史或巡检请求`)

  const changed = initial.concurrency === 1 ? 2 : 1
  await visibility(true)
  const before = requests.length
  await change(changed)
  await wait(1300)
  assert.equal(requests.length, before)
  assert.equal(await radio(initial.concurrency).getAttribute('aria-checked'), 'true')
  await visibility(false)
  await eventually('恢复可见后按版本同步', async () => (await radio(changed).getAttribute('aria-checked')) === 'true')
  assert.equal(count('queue'), 2)
  assert.equal(count('accounts/summary'), 1)
  assert.equal(watch[2].waitMs, 0)
  await eventually('恢复长等待', () => watch.at(-1).waitMs === 25000)
  console.log('✓ 隐藏时停止请求，恢复后立即校验，只重载已变更的队列')

  let aborted = false
  await page.route('**/api/v2/watch', async (route) => {
    if (!aborted && route.request().postDataJSON().waitMs) {
      aborted = true
      await route.abort()
    }
    else {
      await route.continue()
    }
  })
  await change(initial.concurrency)
  await eventually('一次等待失败后退回轻量校验', () => aborted && watch.at(-1).waitMs === 0)
  await eventually('重连后清除错误提示', () => ui.getByRole('button', { name: '重新连接' }).isHidden())
  const after = watch.length
  await wait(1800)
  assert.equal(watch.length, after, '降级时不应连续重试')
  assert.equal(count('queue'), 3)
  assert.deepEqual(requests.filter(p => !p.startsWith('v2/')), [])
  assert.deepEqual(errors, [])
  console.log('✓ 长等待断开后只校验版本，退避期间不重复请求')

  await page.route('**/api/v2/history/query', route => route.abort(), { times: 1 })
  await ui.getByRole('button', { name: '全部记录', exact: true }).click()
  const history = ui.getByRole('region', { name: '全部记录' })
  await history.getByRole('button', { name: '重试', exact: true }).click()
  await eventually('重试只读取历史', () => count('history/query') === 2)
  await history.getByRole('alert').waitFor({ state: 'hidden' })
  await history.getByRole('button', { name: '返回测评' }).click()
  await ui.locator('.account-row').first().waitFor()
  assert.equal(count('queue'), 3)
  assert.equal(count('bootstrap'), 1)
  assert.equal(count('accounts/query'), 1)
  assert.deepEqual(errors, [])
  console.log('✓ 历史加载失败可局部重试，队列、启动数据和账号目录保持原状')
}
finally {
  await browser.close()
  if ((await api.v2('queue')).concurrency !== initial.concurrency)
    await change(initial.concurrency)
}
