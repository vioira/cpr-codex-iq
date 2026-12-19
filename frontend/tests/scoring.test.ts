import type { Report } from '../src/types.ts'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { scoreSamples } from '../src/scoring.ts'

// ModelTrace gpt_reference.jsonl 的前三个公开样本，仅保留数值输出，来源和 MIT 声明见 NOTICE。
const samples = JSON.parse(readFileSync(new URL('./modeltrace-sample.json', import.meta.url), 'utf8')) as string[]
const rawBank = readFileSync(new URL('../../assets/unified_bank.json', import.meta.url), 'utf8')

function report(texts: string[]): Report {
  return {
    id: 1,
    verdict: { kind: 'fingerprint' },
    samples: texts.map((text, index) => ({
      text,
      expectedCount: [309, 321, 337][index] ?? null,
      tokens: { input: null, output: null, reasoning: null },
      elapsedMs: 0,
      firstTextMs: null,
      requestId: String(index),
      observedModel: 'irrelevant',
    })),
  }
}

test('内置参考库可独立评分，结论取自采样内容', () => {
  const assessment = scoreSamples(report(samples), JSON.parse(rawBank))
  assert.deepEqual(assessment.counts, [218, 223, 239])
  assert.equal(assessment.label, 'gpt-5.4')
  assert.equal(assessment.result?.used_outputs, 3)
})

test('参考库不能可靠归因的规则数列会被拒判', () => {
  const outputs = [309, 321, 337].map((n, index) =>
    Array.from({ length: n }, (_, i) => ((i * 157 + index * 13) % 355) + 1).join(','))
  const assessment = scoreSamples(report(outputs), JSON.parse(rawBank))
  assert.equal(assessment.label, '无法确定')
  assert.ok(!assessment.result?.accepted_model)
})

test('轮次或数值不足时避免归因', () => {
  for (const texts of [
    samples.slice(0, 2),
    [
      ...samples.slice(0, 2),
      '1,2,3',
    ],
    [],
  ]) {
    const assessment = scoreSamples(report(texts), undefined)
    assert.equal(assessment.label, '有效样本不足')
    assert.equal(assessment.result, undefined)
  }
})
