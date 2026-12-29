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
  patrolId?: number
  account: Account
  spec: Spec
  status: Status
  createdAt: number
  startedAt: number | null
  finishedAt: number | null
  summary: string
  tokens: Tokens
  observedModel: string | null
  slot: number | null
}

export interface Progress {
  id: number
  round: number
  chars: number
}

export interface Snapshot {
  revision: number
  patrolRevision: number
  patrolActive: boolean
  now: number
  paused: boolean
  concurrency: number
  maxConcurrency: number
  roundLimitMinutes: number
  pending: Job[]
  history: Job[]
  preferences: Spec | null
  progress: Progress[]
  maxPending: number
  historyLimit: number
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
