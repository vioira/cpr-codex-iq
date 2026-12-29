import type { Action, Bootstrap, ChangeSet, Queue, Submission, Versions } from '../types'
import { json } from './client'

export const queueApi = {
  bootstrap: () => json<Bootstrap>('bootstrap'),
  queue: () => json<Queue>('queue'),
  watch: (data: { clientId: string, epoch: string, versions: Versions, waitMs: number, includeProgress: boolean }) => json<ChangeSet>('watch', data),
  submit: (payload: Submission) => json<{ batch: number, duplicate: boolean }>('queue/submit', payload),
  control: (action: Action) => json<{ paused: boolean, concurrency: number }>('queue/control', action),
}
