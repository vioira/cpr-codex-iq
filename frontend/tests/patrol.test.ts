import type { Health, PatrolConfig, PatrolRow, Plan } from '../src/patrol.ts'
import assert from 'node:assert/strict'
import test from 'node:test'
import { accountStates, estimate, isAlarm, isRunning, pendingCount, planTime, scheduleLabel, zoneLabel } from '../src/patrol.ts'

test('巡检用量按每账号的请求数估计，并单独提示上限', () => {
  assert.deepEqual(estimate({ kind: 'interval', hours: 6 }, 5, 3, 59), {
    round: 15,
    peak: 60,
    month: '1800',
    capped: true,
  })
  assert.deepEqual(estimate({ kind: 'interval', hours: 7 }, 1, 1, 4), {
    round: 1,
    peak: 4,
    month: '102–103',
    capped: false,
  })
  assert.deepEqual(estimate({ kind: 'daily', minute: 60 }, 6, 1, 6), {
    round: 6,
    peak: 6,
    month: '180',
    capped: false,
  })
  assert.deepEqual(estimate({ kind: 'weekly', minute: 60, weekday: 7 }, 2, 3, 3), {
    round: 6,
    peak: 6,
    month: '24–30',
    capped: true,
  })
})

test('卡片显示的调度时间遵守计划偏移，跨日和半小时偏移均不依赖浏览器时区', () => {
  const tick = Date.UTC(2026, 11, 31, 17, 5)
  assert.equal(planTime(tick, 480), '01-01 01:05')
  assert.equal(planTime(tick, -330), '12-31 11:35')
  assert.equal(zoneLabel(-330), 'UTC-05:30')
  assert.equal(zoneLabel(345), 'UTC+05:45')
  assert.equal(scheduleLabel({
    schedule: { kind: 'weekly', weekday: 7, minute: 24 * 60 - 1 },
  } as PatrolConfig), '周日 23:59')
})

function row(id: string, health: Health, lastAt: number): PatrolRow {
  return {
    plan: {} as Plan,
    health,
    member: {
      account: { id, name: id },
      waiting: false,
      recent: [health],
      lastAt,
      streak: 0,
      lastId: null,
      summary: '',
      baseline: null,
    },
  }
}

test('首页按账号去重，另一计划的新结果不会掩盖仍异常的账号', () => {
  const badges = accountStates([
    row('a', 'pending', 0),
    row('a', 'normal', 30),
    row('a', 'degraded', 10),
    row('a', 'lowScore', 20),
    row('b', 'recovered', 10),
    row('b', 'review', 15),
    row('c', 'requestError', 3),
    row('c', 'normal', 20),
  ])
  assert.equal(badges.size, 3)
  assert.equal(badges.get('a')?.health, 'lowScore')
  assert.equal(badges.get('b')?.health, 'review')
  assert.equal(badges.get('c')?.health, 'requestError')
  assert.ok(isAlarm('modelChanged') && !isAlarm('watch') && !isAlarm('review') && !isAlarm('interrupted'))
})

test('巡检剩余数量扣除已完成、停止和各种跳过的账号', () => {
  const run = {
    batch: 10,
    startedAt: 20,
    finishedAt: null,
    total: 18,
    finished: 4,
    alarms: 2,
    occupied: 2,
    unavailable: 1,
    limited: 3,
    cancelled: 2,
    error: null,
  }
  assert.equal(pendingCount(run), 6)
  assert.equal(isRunning({ last: null } as Plan), false)
  assert.equal(isRunning({ last: run } as Plan), true)
  assert.equal(isRunning({
    last: { ...run, finishedAt: 25 },
  } as Plan), false)
})
