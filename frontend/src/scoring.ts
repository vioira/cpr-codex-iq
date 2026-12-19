import type { Report } from './types'
import type { FingerprintResult } from './vendor/fingerprint-core.js'
import { analyzeGlobalOutputs, parseNumbers } from './vendor/fingerprint-core.js'

export interface Analysis {
  label: string
  counts: number[]
  result?: FingerprintResult
}

export function scoreSamples(report: Report, data: unknown): Analysis {
  const outputs = report.samples.map(s => ({ text: s.text, expected_count: s.expectedCount ?? 0 }))
  const counts = outputs.map(s => parseNumbers(s.text).length)
  if (outputs.length !== 3 || counts.some((n, i) => n < Math.max(80, Math.ceil(outputs[i]!.expected_count * 0.55))))
    return { label: '有效样本不足', counts }
  const result = analyzeGlobalOutputs(outputs, data)
  const label = result.accepted_model ? result.accepted_model_name : '无法确定'
  return { label, counts, result }
}
