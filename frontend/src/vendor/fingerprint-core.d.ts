export interface FingerprintResult {
  prediction: string
  prediction_name: string
  probability: number
  accepted_model: string | null
  accepted_model_name: string
  unknown_probability: number
  reject_reason_zh: string
  used_outputs: number
  diagnostics: { accepted: boolean, minimum_numbers: number, parsed_numbers: number }[]
  results: { model: string, display_name: string, probability: number }[]
}

export function analyzeGlobalOutputs(outputs: { text: string, expected_count: number }[], bank: unknown): FingerprintResult
export function parseNumbers(text: string): number[]
