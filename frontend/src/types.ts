export type Question = 'candy' | 'fingerprint' | 'pelican' | 'pompeii'
export type PuzzleKind = 'puzzle' | 'solution' | 'rp040'
export type Effort = 'auto' | 'none' | 'minimal' | 'low' | 'medium' | 'high' | 'xhigh' | 'max' | 'ultra' | 'persistent'
export type Status = 'queued' | 'running' | 'cancelling' | 'completed' | 'failed' | 'cancelled' | 'interrupted'
export type Action
  = | { action: 'pause' | 'resume' }
    | { action: 'setConcurrency', concurrency: number }
    | { action: 'cancel', id: number }
    | { action: 'cancelBatch', batch: number }
    | { action: 'cancelAll', revision: number }

export interface Account {
  id: string
  name: string
}

export interface ClientKey extends Account {
  enabled: boolean
}

export interface Choice extends ClientKey {
  allowed: boolean
  modelRestricted: boolean
  email: string | null
}

export interface AccountPage {
  accounts: Choice[]
  nextCursor: string | null
}

export interface Spec {
  clientKeyId: string
  model: string
  question: Question
  effort: Effort
  rp040: boolean
}

export interface Submission {
  nonce: string
  spec: Spec
  accountIds: string[]
}

export interface Tokens {
  input: number | null
  output: number | null
  reasoning: number | null
}

export interface Job {
  id: number
  batch: number
  patrolId?: number | null
  account: Account
  spec: Spec
  status: Status
  createdAt: number
  startedAt: number | null
  finishedAt: number | null
  summary: string
  tokens: Tokens
  observedModel: string | null
  hasReport: boolean
}

export interface Progress {
  id: number
  round: number
  chars: number
}

export type Pending = Pick<Job, 'id' | 'account' | 'spec' | 'batch' | 'status' | 'startedAt' | 'patrolId'>
export type Recent = Pick<Job, 'id' | 'spec' | 'status' | 'summary' | 'startedAt' | 'finishedAt'>
export interface Versions {
  queue: number
  history: number
  plans: number
  members: number
  patrolHistory: number
  badges: number
}
export interface Limits {
  maxConcurrency: number
  roundLimitMinutes: number
  maxPending: number
  historyLimit: number
  maxDaily: number
  maxMembers: number
  maxPlans: number
}
export interface Bootstrap {
  revision: number
  epoch: string
  versions: Versions
  now: number
  preferences: Spec | null
  limits: Limits
}
export interface ChangeSet extends Pick<Bootstrap, 'epoch' | 'versions' | 'now'> {
  revision: number
  progress?: Progress[]
}
export interface Queue {
  revision: number
  version: number
  paused: boolean
  patrolActive: boolean
  waiting: number | null
  concurrency: number
  pending: Pending[]
}

export interface Page<T> {
  total: number
  items: T[]
}
export interface Archive<T> extends Page<T> {
  orderedIds: number[]
}
export interface HistoryPage extends Archive<Job> {
  completed: number
  failed: number
  count: number
  revision: number
  version: number
}
export interface HistoryFilter {
  page?: number
  pageSize?: number
  keyword?: string
  question?: Question
  status?: Status
  accountId?: string
  version?: number
}

export interface Sample {
  requestId: string
  observedModel: string | null
  text: string
  tokens: Tokens
  elapsedMs: number
  firstTextMs: number | null
  expectedCount: number | null
  prompt?: string
  truncated?: boolean
  recovered?: boolean
}

export type Verdict
  = | { kind: 'candy', answer: number, correct: boolean }
    | { kind: 'pelican' | 'fingerprint' }
    | { kind: 'review', reason: string }
    | { kind: 'pompeii', score: number, correct: string[], extra: string[], missing: string[], ignored: string[] }

export interface Fingerprint {
  decision: 'scored' | 'partial' | 'unscorable' | 'not_model'
  results: { model: string, display_name: string, score: number, probability: number | null }[]
  counts: number[]
  used: number
  builtAt: string
}

export interface Report {
  canRescore: boolean
  fingerprint?: Fingerprint
  id: number
  verdict: Verdict | null
  samples: Sample[]
}

export type Prompts = Record<Question, string[]>

export interface BridgeRequest {
  method: 'GET' | 'POST'
  path: string
  contentType?: string
  body?: string
}
export interface BridgeResponse {
  status: number
  contentType: string
  body: ArrayBuffer
}
export interface PluginHost {
  version: number
  page: Readonly<{ id: string, title: string, titleHref?: string }>
  openExternal: (url: string) => Promise<void>
  request: (payload: BridgeRequest) => Promise<BridgeResponse>
}

declare global {
  interface Window {
    codexProxyPlugin?: PluginHost
  }
}
