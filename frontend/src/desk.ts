import type { InjectionKey } from 'vue'
import type { AccountFilter } from './selection'
import type { AccountPage, Action, Choice, ClientKey, Effort, Job, Prompts, Question, Snapshot, Spec, Submission } from './types'
import { computed, inject, nextTick, onMounted, onUnmounted, provide, reactive, ref, shallowRef } from 'vue'
import { api, ApiError, errorText } from './api'
import { nonce, topics } from './display'
import { availableSelection } from './selection'

const key: InjectionKey<ReturnType<typeof createDesk>> = Symbol('evaluation')
type Page = 'home' | 'history'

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
  const details = shallowRef<{ jobs: Job[], initialIndex: number }>()
  const snapshot = shallowRef<Snapshot>()
  const prompts = shallowRef<Prompts>()
  const keys = shallowRef<ClientKey[]>([])
  const accounts = shallowRef<Choice[]>([])
  const models = shallowRef<string[]>([])
  const clientKeyId = ref('')
  const model = ref('')
  const effort = ref<Effort>('auto')
  const question = ref<Question>('candy')
  const rp040 = ref(false)
  const selection = ref<string[]>([])
  const accountSearch = ref('')
  const accountFilter = ref<AccountFilter>('all')
  const catalogBusy = ref(true)
  const catalogError = ref('')
  const syncError = ref('')
  const actionError = ref('')
  const busy = ref<'control' | 'submit' | 'clear' | 'upload' | ''>('')
  const loading = ref(true)
  const now = ref(Date.now())
  const showPrompts = ref(false)

  const pending = computed(() => snapshot.value?.pending ?? [])
  const history = computed(() => snapshot.value?.history ?? [])
  const concurrency = computed(() => snapshot.value?.concurrency ?? 1)
  const occupied = computed(() => new Map(pending.value.map(j => [j.account.id, j])))
  const capacity = computed(() => Math.max(0, (snapshot.value?.maxPending ?? 100) - pending.value.length))
  const estimated = computed(() => topics[question.value].calls * selection.value.length)
  const spec = computed<Spec>(() => ({
    model: model.value,
    clientKeyId: clientKeyId.value,
    effort: effort.value,
    question: question.value,
    rp040: question.value === 'pompeii' && rp040.value,
  }))
  const canStart = computed(() => !!snapshot.value && !loading.value && !busy.value && !catalogBusy.value
    && !syncError.value && !catalogError.value && !!spec.value.clientKeyId && !!spec.value.model
    && (!spec.value.rp040 || snapshot.value.rp040Ready)
    && selection.value.length > 0 && selection.value.length <= capacity.value)

  let catalogGeneration = 0
  let syncGeneration = 0
  let timer = 0
  let alive = true
  let serverOffset = 0
  let lastRequest: Submission | undefined
  let homeScroll = 0

  async function navigate(next: Page) {
    const app = document.getElementById('app')
    if (next === 'history')
      homeScroll = app?.scrollTop ?? 0
    page.value = next
    await nextTick()
    if (next === 'history') {
      app?.scrollTo({ top: 0 })
      document.getElementById('history-title')?.focus({ preventScroll: true })
    }
    else {
      app?.scrollTo({ top: homeScroll })
      document.getElementById('view-history')?.focus({ preventScroll: true })
    }
  }

  function prune() {
    if (catalogBusy.value)
      return
    const filtered = availableSelection(selection.value, accounts.value, occupied.value)
    if (filtered.length !== selection.value.length)
      selection.value = filtered
  }

  function schedule() {
    window.clearTimeout(timer)
    if (!alive || document.hidden)
      return
    const delay = syncError.value
      ? 4500
      : pending.value.length ? 1100 : 5500
    timer = window.setTimeout(() => void sync(), delay)
  }

  async function sync() {
    const generation = ++syncGeneration
    try {
      const state = await api.status()
      if (generation !== syncGeneration)
        return
      snapshot.value = state
      serverOffset = state.now - Date.now()
      now.value = state.now
      syncError.value = ''
      prune()
    }
    catch (error) {
      if (generation === syncGeneration)
        syncError.value = errorText(error)
    }
    finally {
      if (generation === syncGeneration)
        schedule()
    }
  }

  async function loadCatalog(mode: 'all' | 'models' | 'accounts' = 'all', strict = false) {
    const generation = ++catalogGeneration
    catalogBusy.value = true
    catalogError.value = ''
    const desiredKey = clientKeyId.value
    const desiredModel = model.value
    try {
      if (mode === 'all') {
        const list = await api.keys()
        if (generation !== catalogGeneration)
          return
        keys.value = list
        if (!list.some(k => k.id === desiredKey && k.enabled)) {
          clientKeyId.value = strict
            ? ''
            : list.find(k => k.enabled)?.id ?? ''
          if (!clientKeyId.value)
            throw new ApiError(strict ? '原密钥不可用，请重新选择' : '请先在左侧 API 密钥中创建或启用一个密钥')
        }
      }
      if (mode !== 'accounts') {
        const keyId = clientKeyId.value
        const list = await api.models(keyId)
        if (generation !== catalogGeneration)
          return
        models.value = Array.from(new Set(list))
        model.value = list.includes(desiredModel)
          ? desiredModel
          : strict
            ? ''
            : list[0] ?? ''
        if (!model.value)
          throw new ApiError(strict ? '原模型不可用，请重新选择' : '当前密钥没有可用模型，请检查分组和上游目录')
      }
      const choices = new Map<string, Choice>()
      const seen = new Set<string>()
      let cursor: string | null = null
      do {
        const next: AccountPage = await api.accountPage(clientKeyId.value, model.value, cursor)
        if (generation !== catalogGeneration)
          return
        for (const choice of next.accounts)
          choices.set(choice.id, choice)
        cursor = next.nextCursor
        if (cursor && seen.has(cursor))
          throw new ApiError('账号列表发生变化，请刷新后重试')
        if (cursor)
          seen.add(cursor)
      } while (cursor)
      accounts.value = Array.from(choices.values())
    }
    catch (error) {
      if (generation === catalogGeneration) {
        catalogError.value = errorText(error)
        accounts.value = []
      }
    }
    finally {
      if (generation === catalogGeneration) {
        catalogBusy.value = false
        prune()
      }
    }
  }

  function openReport(job: Job, jobs = history.value) {
    // 固定打开时的记录顺序和筛选范围，新完成的测试不会改变正在查看的位置。
    const initialIndex = jobs.findIndex(item => item.id === job.id)
    if (initialIndex >= 0)
      details.value = { jobs, initialIndex }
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
    if (!catalogError.value && !selection.value.length)
      actionError.value = '该账号已不可选，请检查账号状态和密钥权限'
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

  async function start() {
    if (!canStart.value)
      return false
    const payload = {
      spec: spec.value,
      accountIds: [...selection.value],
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
        if (error instanceof ApiError && error.status >= 400 && error.status < 500)
          lastRequest = undefined
        throw error
      }
      lastRequest = undefined
      selection.value = []
    })
  }

  function selectKey(value: string | undefined) {
    if (!value || value === clientKeyId.value)
      return
    clientKeyId.value = value
    models.value = []
    void loadCatalog('models')
  }

  function selectModel(value: string | undefined) {
    if (!value || value === model.value)
      return
    model.value = value
    void loadCatalog('accounts')
  }

  async function importImage(file: File) {
    return mutate('upload', async () => {
      if (file.size !== 279909)
        throw new ApiError('请选择 RP040 v3 的原始 question.png，文件大小不符')
      await api.importImage(await file.arrayBuffer())
      rp040.value = true
    })
  }

  function onVisibilityChange() {
    if (document.hidden)
      window.clearTimeout(timer)
    else
      void sync()
  }

  let stopTick = () => {}
  onMounted(async () => {
    document.addEventListener('visibilitychange', onVisibilityChange)
    const tick = window.setInterval(() => {
      if (!document.hidden && pending.value.length)
        now.value = Date.now() + serverOffset
    }, 1000)
    stopTick = () => window.clearInterval(tick)
    await sync()
    const defaults = snapshot.value?.preferences
    if (defaults) {
      clientKeyId.value = defaults.clientKeyId
      model.value = defaults.model
      question.value = defaults.question
      effort.value = defaults.effort
      rp040.value = defaults.rp040 && !!snapshot.value?.rp040Ready
    }
    loading.value = false
    await loadCatalog()
  })
  onUnmounted(() => {
    alive = false
    stopTick()
    document.removeEventListener('visibilitychange', onVisibilityChange)
    window.clearTimeout(timer)
  })

  return reactive({
    page,
    navigate,
    details,
    openReport,
    snapshot,
    prompts,
    keys,
    accounts,
    models,
    clientKeyId,
    model,
    effort,
    question,
    rp040,
    selection,
    accountSearch,
    accountFilter,
    catalogBusy,
    catalogError,
    syncError,
    actionError,
    busy,
    loading,
    now,
    showPrompts,
    pending,
    history,
    concurrency,
    occupied,
    capacity,
    estimated,
    spec,
    canStart,
    sync,
    configure,
    importImage,
    start,
    selectKey,
    selectModel,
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
