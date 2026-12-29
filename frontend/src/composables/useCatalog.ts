import type { Ref } from 'vue'
import type { Choice, ClientKey } from '../types'
import { onScopeDispose, ref, shallowRef, watch } from 'vue'
import { api, ApiError, errorText } from '../api'

export function useCatalog(active: Ref<boolean>, selection: Ref<string[]>) {
  const keys = shallowRef<ClientKey[]>([])
  const accounts = shallowRef<Choice[]>([])
  const models = shallowRef<string[]>([])
  const clientKeyId = ref('')
  const model = ref('')
  const catalogBusy = ref(true)
  const catalogError = ref('')
  const catalogMore = ref(false)
  const pagingBusy = ref(false)
  const pagingError = ref('')
  let source: ReturnType<typeof api.directory> | undefined
  let interrupted = false
  let resume: (() => Promise<void>) | undefined
  const visibleIds = shallowRef<string[]>([])
  let catalogGeneration = 0
  let rechecking = false
  let offset = 0

  async function loadCatalog(mode: 'all' | 'models' | 'accounts' = 'all', strict = false) {
    const generation = ++catalogGeneration
    source = undefined
    catalogMore.value = false
    pagingBusy.value = false
    pagingError.value = ''
    catalogBusy.value = true
    interrupted = false
    resume = () => loadCatalog(mode, strict)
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
      if (mode === 'all' || mode === 'models') {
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
      // 首屏只读取宿主第一段目录。复用、刷新、切换密钥时先找到跨页选中的账号再校验。
      const directory = api.directory(clientKeyId.value, model.value)
      do {
        await directory.next()
        if (generation !== catalogGeneration)
          return
      } while (directory.more && (!directory.entries.size || selection.value.some(id => !directory.entries.has(id))))
      source = directory
      catalogMore.value = directory.more
      accounts.value = Array.from(directory.entries.values())
    }
    catch (error) {
      if (generation === catalogGeneration) {
        catalogError.value = errorText(error)
        accounts.value = []
      }
    }
    finally {
      if (generation === catalogGeneration) {
        resume = undefined
        catalogBusy.value = false
        offset = 0
      }
    }
  }

  async function moreAccounts(all = false) {
    const directory = source
    if (!directory?.more || !active.value || pagingBusy.value)
      return false
    pagingBusy.value = true
    pagingError.value = ''
    const before = directory.entries.size
    try {
      do {
        await directory.next()
        if (source !== directory)
          return false
        if (!all && before !== directory.entries.size)
          break
      } while (active.value && directory.more)
      return active.value
    }
    catch (e) {
      if (source === directory)
        pagingError.value = errorText(e)
      return false
    }
    finally {
      if (source === directory) {
        accounts.value = Array.from(directory.entries.values())
        catalogMore.value = directory.more
        pagingBusy.value = false
      }
    }
  }

  // 刷新受限账号时按批轮转，保留已经读取的目录。
  async function recheckAccounts(includeVisible = true) {
    if (!active.value || rechecking || catalogBusy.value || catalogError.value || !model.value)
      return
    const ids = new Set(includeVisible
      ? visibleIds.value
      : [])
    const restricted = accounts.value.filter(a => a.enabled && !a.allowed)
    if (offset >= restricted.length)
      offset = 0
    for (const account of restricted.slice(offset)) {
      if (ids.size >= 100)
        break
      ids.add(account.id)
      offset++
    }
    if (!ids.size)
      return
    rechecking = true
    const directory = source
    if (!directory) {
      rechecking = false
      return
    }
    try {
      const access = await api.access(clientKeyId.value, model.value, [...ids])
      if (directory !== source)
        return
      for (const item of access) {
        const account = directory.entries.get(item.id)
        if (account && (account.allowed !== item.allowed || account.modelRestricted !== item.modelRestricted)) {
          directory.entries.set(item.id, {
            ...account,
            ...item,
          })
        }
      }
      accounts.value = Array.from(directory.entries.values())
    }
    catch {
      // 暂时失联时保留列表。提交和执行各自仍会重新验权。
    }
    finally {
      rechecking = false
    }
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

  watch(active, (value, _, cleanup) => {
    if (!value) {
      if (resume) {
        interrupted = true
        catalogGeneration++
      }
      return
    }
    if (interrupted && resume)
      void resume()
    else
      void recheckAccounts()
    const timer = window.setInterval(() => void recheckAccounts(false), 30000)
    cleanup(() => window.clearInterval(timer))
  }, { immediate: true })
  onScopeDispose(() => catalogGeneration++)

  return {
    keys,
    accounts,
    models,
    clientKeyId,
    model,
    catalogBusy,
    catalogError,
    catalogMore,
    pagingBusy,
    pagingError,
    moreAccounts,
    visibleIds,
    loadCatalog,
    recheckAccounts,
    selectKey,
    selectModel,
  }
}
