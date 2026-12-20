// 使用生产 iframe、管理桥、宿主样式与插件状态，没有模拟浏览器 API。
import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { chromium } from 'playwright-core'
import { connect, eventually, mock, origin } from './host.mjs'

const api = await connect()
await api.idle()
const browser = await chromium.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/google-chrome' })
const page = await browser.newPage({
  viewport: { width: 1440, height: 970 },
  locale: 'zh-CN',
  timezoneId: 'Asia/Shanghai',
  colorScheme: 'light',
})
const errors = []
page.setDefaultTimeout(15000)
page.on('pageerror', error => errors.push(error.name))
await page.context().addCookies(api.cookies)
await mkdir('artifacts/screenshots', { recursive: true })
const ui = page.frameLocator('iframe')
const button = name => ui.getByRole('button', { name, exact: true })
const topic = name => ui.locator('.topic').filter({ hasText: name })
const row = name => ui.locator('.account-row').filter({ hasText: name })
const report = ui.locator('[data-page="report"]')
const latest = ui.locator('[aria-labelledby="recent-title"]')
const capture = async (name) => {
  await page.screenshot({ path: `artifacts/screenshots/${name}.png`, animations: 'disabled' })
}
async function fit() {
  const [width, content] = await ui.locator('body').evaluate(b => [b.ownerDocument.documentElement.clientWidth, b.scrollWidth])
  assert.ok(content <= width + 1, `插件横向溢出 ${content} > ${width}`)
}

let stage = '管理页加载'
try {
  await page.goto(origin + api.route, { waitUntil: 'domcontentloaded' })
  await row('竹影').waitFor()
  await fit()
  assert.equal(await ui.locator('.topic').count(), 4)
  await mock({ reset: true, fail: '', delay: 340, wrong: '', noUsage: false, openDelay: 0 })
  stage = '选择题目、模型和推理强度'
  await topic('糖果题').click()
  await ui.locator('[aria-labelledby="model-label"][role=combobox]').click()
  await ui.getByRole('option', { name: 'gpt-5.5', exact: true }).click()
  await ui.locator('[aria-labelledby="effort-label"][role=combobox]').click()
  await ui.getByRole('option', { name: '高 · high', exact: true }).click()
  await row('青岚').click()
  await row('竹影').click()
  await button('批量测试').click()
  await ui.locator('#batch-confirm').waitFor()
  assert.equal((await mock()).log.length, 0)
  await capture('confirmation')
  stage = '跨题互斥、刷新与暂停'
  await ui.locator('#batch-confirm').click()
  await button('暂停').click()
  await button('继续').waitFor()
  await topic('画鹈鹕').click()
  assert.ok(await row('竹影').locator('input').isDisabled())
  await page.reload({ waitUntil: 'domcontentloaded' })
  await button('继续').waitFor()
  await row('竹影').waitFor()
  assert.ok(await row('竹影').locator('input').isDisabled())
  await button('继续').click()
  await eventually('糖果题完成', async () => {
    const state = await api('status')
    return state.pending.length === 0 && state.history[0]?.summary === '正确 · 21 颗'
  })
  const log = (await mock()).log
  assert.deepEqual(log.map(i => i.name), ['test-2', 'test-0'])
  assert.ok(log.every(i => i.model === 'gpt-5.5' && i.effort === 'high' && i.running === 1))
  await latest.getByText('正确 · 21 颗', { exact: true }).first().waitFor()
  console.log('✓ 真实管理页交互、刷新恢复和上游绑定')

  stage = '单账号和 SVG'
  await mock({ delay: 75 })
  await topic('画鹈鹕').click()
  await row('白露').click()
  await button('开始测试').click()
  await latest.getByText('查看 SVG', { exact: true }).first().click()
  await report.locator('img').waitFor()
  await button('查看静帧').click()
  await button('播放动画').click()
  await button('重播').click()
  await eventually('SVG 预览', () => report.locator('img').evaluate(img => img.naturalWidth > 0))
  await capture('svg')
  await button('返回测评').click()

  stage = '指纹检测和题图'
  await api('submit', api.batch('fingerprint', [5]))
  await api('submit', api.batch('pompeii', [4]))
  await api.idle()
  await page.reload({ waitUntil: 'domcontentloaded' })
  await latest.getByText('F1 · 93.8%').first().click()
  await report.locator('img').last().waitFor()
  await eventually('庞贝两张图片加载', async () => {
    const sizes = await report.locator('img').evaluateAll(items => items.map(img => img.naturalWidth))
    return sizes.length === 2 && sizes.every(size => size > 0)
  })
  await capture('pompeii')
  await button('返回测评').click()
  await latest.locator('button').filter({ hasText: '指纹检测' }).first().click()
  const fingerprint = report.getByText('指纹推测', { exact: true })
  await fingerprint.waitFor()
  assert.ok((await fingerprint.locator('..').innerText()).includes('gpt-5.4'))
  assert.equal(await report.locator('ol li').count(), 3)
  await button('查看题目').click()
  const job = (await api('status')).history.find(j => j.spec.question === 'fingerprint')
  const saved = await api('report', { id: job.id })
  for (const sample of saved.samples)
    await report.getByText(sample.prompt).waitFor()
  await button('收起题目').click()
  await report.getByText('第 3 轮', { exact: true }).click()
  await fit()
  await capture('fingerprint')
  await button('返回测评').click()
  await row('白露').waitFor()
  await capture('desktop')

  stage = '主题与窄屏'
  await page.locator('button[aria-label="切换暗黑模式"]').click()
  await eventually('主题传入插件', () => ui.locator('.topic').first().evaluate(
    b => Number(getComputedStyle(b).backgroundColor.match(/\d+/)?.[0] || 255) < 128,
  ))
  await capture('dark')
  await page.setViewportSize({ width: 390, height: 844 })
  await eventually('移动端布局', () => ui.locator('body').evaluate(b => b.clientWidth < 400))
  await fit()
  await capture('mobile')
  await page.setViewportSize({ width: 320, height: 700 })
  await eventually('320 px 窄屏', () => ui.locator('body').evaluate(b => b.clientWidth <= 320))
  await fit()
  stage = '窄屏指纹报告和部分排名'
  await mock({ reset: true, third: 'fail', delay: 10 })
  await api('submit', api.batch('fingerprint', [5]))
  await api.idle()
  await page.reload({ waitUntil: 'domcontentloaded' })
  await latest.locator('button').filter({ hasText: '指纹检测' }).first().click()
  await report.getByText(/仅展示初步排名/).waitFor()
  assert.equal(await report.locator('ol li').count(), 3)
  assert.ok(!(await report.locator('ol').innerText()).includes('%'))
  await fit()
  await mock({ third: '' })
  await button('返回测评').click()
  stage = '历史筛选和复用配置'
  await button('全部记录').click()
  await ui.getByPlaceholder('搜索账号、模型或批次').fill('青岚')
  await ui.getByRole('button', { name: '打开 青岚 · 备用 的详情' }).first().click()
  await report.getByText(/参考答案 21 颗/).waitFor()
  await fit()
  await button('复用配置').click()
  await row('青岚').locator('input:checked').waitFor({ state: 'attached' })
  assert.equal((await api('status')).pending.length, 0)
  assert.deepEqual(errors, [])
  console.log('✓ 单账号、四类报告、深色模式、窄屏及历史复用')
}
catch (error) {
  console.error(`::error::浏览器验收失败 · ${stage} · ${error.name}`)
  await capture('failure').catch(() => {})
  throw error
}
finally {
  await browser.close()
}
