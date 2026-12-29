import type { Job, Prompts, PuzzleKind, Report } from '../types'
import { ApiError, json, request } from './client'

export const reportsApi = {
  report: (id: number) => json<{ job: Job, report: Report | null }>('reports/detail', { id }),
  rescore: (id: number) => json<{ id: number }>('reports/rescore', { id }),
  questions: () => json<Prompts>('questions'),
  image: async (kind: PuzzleKind) => {
    const { body, contentType } = await request(kind)
    return new Promise<string>((resolve, reject) => {
      const reader = new FileReader()
      reader.onload = () => resolve(String(reader.result))
      reader.onerror = () => reject(new ApiError('无法读取题图'))
      reader.readAsDataURL(new Blob([body], { type: contentType }))
    })
  },
}
