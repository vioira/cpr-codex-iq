import type { InjectionKey } from 'vue'
import type { AccountFilter } from './selection'
import type { Action, Effort, Job, Prompts, Question, Spec, Submission } from './types'
import { computed, inject, nextTick, provide, reactive, ref, shallowRef, watch } from 'vue'
import { api, ApiError, errorText } from './api'
import { useCatalog } from './composables/useCatalog'
import { usePatrol } from './composables/usePatrol'
import { useQueue } from './composables/useQueue'
import { useSync } from './composables/useSync'
import { nonce, topics } from './display'
import { accountRestriction, availableSelection, permitted } from './selection'

const key: InjectionKey<ReturnType<typeof createDesk>> = Symbol('evaluation')
type Page = 'home' | 'history' | 'patrol'

export function useDesk() {
  const value = inject(key)
  if (!value)
    throw new Error('测评上下文未初始化')
  return value
}

export function provideDesk() {
  const desk = createDesk()
  provide(key, desk)
  return desk
}

function createDesk() {
  const page = ref<Page>('home')
  const state = useSync()
  const { bootstrap, visible, versions, epoch, queue, syncError, sync } = state
  const limits = computed(() => bootstrap.value?.limits)
  const loading = computed(() => !queue.value || !bootstrap.value)
  const canRead = computed(() => visible.value && !loading.value)
  const queueState = useQueue(queue, limits)
  const { pending, occupied, capacity } = queueState
  const selection = ref<string[]>([])
  const catalog = useCatalog(computed(() => canRead.value && page.value === 'home'), selection)
  const { accounts, keys, clientKeyId, model, catalogBusy, catalogError, loadCatalog, recheckAccounts } = catalog
  const patrol = usePatrol(computed(() => canRead.value && page.value === 'patrol'), epoch, versions, limits, state.serverNow, sync)
  const patrolAccount = ref<string>()
  const alarms = ref(0)
  const details = shallowRef<{ ids: number[], initialIndex: number }>()
  const prompts = shallowRef<Prompts>()
  const effort = ref<Effort>('auto')
  const question = ref<Question>('candy')
  const rp040 = ref(false)
  const accountSearch = ref('')
  const accountFilter = ref<AccountFilter>('all')
  const actionError = ref('')
  const busy = ref<'control' | 'submit' | 'clear' | ''>('')
  const showPrompts = ref(false)
  const estimated = computed(() => topics[question.value].calls * selection.value.length)
  const accountsById = computed(() => new Map(accounts.value.map(a => [a.id, a])))
  const selectedAccounts = computed(() => selection.value.map(id => accountsById.value.get(id)).filter(a => a !== undefined))
  const keyName = computed(() => keys.value.find(k => k.id === clientKeyId.value)?.name)
  const spec = computed<Spec>(() => ({
    model: model.value,
    clientKeyId: clientKeyId.value,
    effort: effort.value,
    question: question.value,
    rp040: question.value === 'pompeii' && rp040.value,
  }))
  const ready = computed(() => canRead.value && !busy.value && !catalogBusy.value
    && !syncError.value && !catalogError.value && !!spec.value.clientKeyId && !!spec.value.model
    && capacity.value > 0)
  const canStart = computed(() => ready.value && selection.value.length > 0 && selection.value.length <= capacity.value
    && selectedAccounts.value.length === selection.value.length)
  const canStartSingle = computed(() => ready.value && !selection.value.length)

  let lastRequest: Submission | undefined
  let homeScroll = 0

  async function navigate(next: Page, accountId?: string) {
    const previous = page.value
    patrolAccount.value = accountId
    const app = document.getElementById('app')
    if (previous === 'home')
      homeScroll = app?.scrollTop ?? 0
    page.value = next
    await nextTick()
    if (next === 'patrol' && accountId)
      return
    if (next !== 'home') {
      app?.scrollTo({ top: 0 })
      document.getElementById(`${next}-title`)?.focus({ preventScroll: true })
    }
    else {
      app?.scrollTo({ top: homeScroll })
      document.getElementById(`view-${previous}`)?.focus({ preventScroll: true })
    }
  }

  function prune() {
    if (catalogBusy.value)
      return
    const filtered = availableSelection(selection.value, accounts.value, occupied.value)
    if (filtered.length !== selection.value.length)
      selection.value = filtered
  }

  watch([occupied, accounts, catalogBusy], prune, { flush: 'sync' })
  watch(() => pending.value.length, (count, previous) => {
    if (!count && previous)
      void recheckAccounts()
  })
  watch(bootstrap, (init) => {
    if (!init)
      return
    if (init.preferences) {
      const defaults = init.preferences
      clientKeyId.value = defaults.clientKeyId
      model.value = defaults.model
      question.value = defaults.question
      effort.value = defaults.effort
      rp040.value = defaults.rp040
    }
    void loadCatalog()
  }, { once: true })

  function openReport(id: number, ids: number[]) {
    // 报告导航冻结打开时的筛选和排序，正文仅按当前 ID 读取。
    const initialIndex = ids.indexOf(id)
    if (initialIndex >= 0) {
      details.value = {
        ids: [...ids],
        initialIndex,
      }
    }
  }

  async function configure(job: Job) {
    if (busy.value || occupied.value.has(job.account.id))
      return
    const original = job.spec
    clientKeyId.value = original.clientKeyId
    model.value = original.model
    effort.value = original.effort
    question.value = original.question
    rp040.value = original.rp040
    showPrompts.value = false
    page.value = 'home'
    details.value = undefined
    actionError.value = ''
    accountSearch.value = ''
    accountFilter.value = 'selected'
    selection.value = [job.account.id]
    await loadCatalog('all', true)
    if (!catalogError.value && !selection.value.length) {
      const account = accounts.value.find(a => a.id === job.account.id)
      actionError.value = (account && accountRestriction(account)?.hint) || '该账号已不可选，请刷新账号列表'
    }
    await nextTick()
    document.getElementById('account-title')?.focus()
  }

  async function mutate(kind: Exclude<typeof busy.value, ''>, run: () => Promise<void>) {
    if (busy.value)
      return false
    busy.value = kind
    actionError.value = ''
    try {
      await run()
      return true
    }
    catch (error) {
      actionError.value = errorText(error)
      return false
    }
    finally {
      await sync()
      busy.value = ''
    }
  }

  async function start(singleId?: string) {
    if (singleId !== undefined) {
      const account = accountsById.value.get(singleId)
      if (!canStartSingle.value || !account || !permitted(account, occupied.value))
        return false
    }
    else if (!canStart.value) {
      return false
    }
    const payload = {
      spec: spec.value,
      accountIds: singleId === undefined
        ? [...selection.value]
        : [singleId],
    }
    const fingerprint = JSON.stringify(payload)
    if (!lastRequest || JSON.stringify({ spec: lastRequest.spec, accountIds: lastRequest.accountIds }) !== fingerprint) {
      lastRequest = {
        ...payload,
        nonce: nonce(),
      }
    }
    const request = lastRequest
    return mutate('submit', async () => {
      try {
        await api.submit(request)
      }
      catch (error) {
        if (error instanceof ApiError && error.status >= 400 && error.status < 500) {
          lastRequest = undefined
          if (error.status === 403 || error.status === 409)
            void recheckAccounts()
        }
        throw error
      }
      lastRequest = undefined
      selection.value = []
    })
  }

  return reactive({
    ...state,
    ...queueState,
    ...catalog,
    limits,
    canRead,
    alarms,
    page,
    patrol,
    patrolAccount,
    navigate,
    details,
    openReport,
    prompts,
    effort,
    question,
    rp040,
    selection,
    accountSearch,
    accountFilter,
    actionError,
    busy,
    loading,
    showPrompts,
    estimated,
    selectedAccounts,
    keyName,
    spec,
    canStart,
    canStartSingle,
    configure,
    start,
    refresh: async () => {
      await Promise.all([
        sync(),
        loadCatalog(),
      ])
    },
    control: (action: Action) => mutate('control', async () => { await api.control(action) }),
    clear: (revision: number) => mutate('clear', async () => { await api.clear(revision) }),
  })
}
