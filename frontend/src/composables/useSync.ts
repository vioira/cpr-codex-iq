import type { Bootstrap, Progress, Queue } from '../types'
import { onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { api, errorText } from '../api'
import { nonce } from '../display'

// 页面只有一个变更订阅。写操作、恢复可见和打开进度面板会抢先校验版本。
// 管理桥不提供 AbortSignal，使用 clientId 在插件端释放同一页的旧等待。
export function useSync() {
  const clientId = nonce()
  const bootstrap = shallowRef<Bootstrap>()
  const queue = shallowRef<Queue>()
  const versions = shallowRef<Bootstrap['versions']>()
  const revision = ref(0)
  const epoch = ref('')
  const progress = shallowRef<Progress[]>([])
  const showProgress = ref(false)
  const visible = ref(!document.hidden)
  const syncError = ref('')
  const now = ref(Date.now())
  let generation = 0
  let alive = true
  let offset = 0
  let timer = 0
  let queueRead: { epoch: string, version: number, result: Promise<Queue> } | undefined
  let failures = 0
  let fallbackUntil = 0

  const serverNow = () => Date.now() + offset
  function readQueue(version: number) {
    if (queueRead?.epoch === epoch.value && queueRead.version === version)
      return queueRead.result
    const result = api.queue().finally(() => {
      if (queueRead?.result === result)
        queueRead = undefined
    })
    queueRead = { epoch: epoch.value, version, result }
    return result
  }

  function schedule(delay: number) {
    window.clearTimeout(timer)
    if (alive && visible.value)
      timer = window.setTimeout(() => void check(false), delay)
  }

  async function check(immediate: boolean) {
    if (!alive || !visible.value)
      return
    const current = ++generation
    window.clearTimeout(timer)
    const started = Date.now()
    const fallback = started < fallbackUntil
    const waitMs = immediate || fallback
      ? 0
      : 25000
    try {
      if (!bootstrap.value || !versions.value || !queue.value) {
        const [init, initialQueue] = await Promise.all([
          api.bootstrap(),
          readQueue(-1),
        ])
        if (current !== generation)
          return
        bootstrap.value = init
        epoch.value = init.epoch
        // 并行首屏请求可能跨越一次提交，等待游标必须使用实际显示的队列版本。
        versions.value = {
          ...init.versions,
          queue: Math.min(initialQueue.version, init.versions.queue),
        }
        queue.value = initialQueue
        revision.value = Math.min(init.revision, initialQueue.revision)
        offset = init.now - Date.now()
      }
      else {
        const update = await api.watch({
          clientId,
          epoch: epoch.value,
          versions: versions.value,
          includeProgress: showProgress.value,
          waitMs,
        })
        if (current !== generation)
          return
        if (epoch.value !== update.epoch) {
          bootstrap.value = undefined
          progress.value = []
          schedule(0)
          return
        }
        // 代理提前返回相同游标时也需要退避，避免空响应形成紧密循环。
        if (waitMs && Date.now() - started < 400 && revision.value === update.revision
          && JSON.stringify(versions.value) === JSON.stringify(update.versions)) {
          fallbackUntil = Date.now() + 60000
        }
        offset = update.now - Date.now()
        if (update.versions.queue !== queue.value.version) {
          const fresh = await readQueue(update.versions.queue)
          if (current !== generation)
            return
          queue.value = fresh
        }
        // 清空和停止全部的凭据必须对应完整的版本集合。若取队列期间发生了新提交，
        // 保留通知的旧游标，下一次等待会立即返回并补齐历史、巡检等变化。
        revision.value = update.revision
        versions.value = update.versions
        progress.value = update.progress ?? []
      }
      now.value = serverNow()
      failures = 0
      syncError.value = ''
      schedule(Date.now() < fallbackUntil
        ? (showProgress.value && queue.value.pending.some(job => job.status !== 'queued')
            ? 2000
            : 10000)
        : 0)
    }
    catch (e) {
      if (current !== generation)
        return
      if (waitMs)
        fallbackUntil = Date.now() + 60000
      syncError.value = errorText(e)
      schedule(Math.min(30000, 1000 * 2 ** Math.min(failures++, 5)) + Math.random() * 500)
    }
  }

  function visibility() {
    visible.value = !document.hidden
    if (visible.value) {
      void check(true)
    }
    else {
      generation++
      window.clearTimeout(timer)
    }
  }
  watch(showProgress, (open) => {
    if (!open)
      progress.value = []
    if (bootstrap.value)
      void check(true)
  })
  watch(() => showProgress.value && visible.value && !!queue.value?.pending.length, (running, _, cleanup) => {
    if (running) {
      const tick = window.setInterval(() => {
        now.value = serverNow()
      }, 1000)
      cleanup(() => window.clearInterval(tick))
    }
  })
  onMounted(() => {
    document.addEventListener('visibilitychange', visibility)
    void check(true)
  })
  onUnmounted(() => {
    alive = false
    generation++
    document.removeEventListener('visibilitychange', visibility)
    window.clearTimeout(timer)
  })

  return {
    bootstrap,
    queue,
    versions,
    revision,
    epoch,
    progress,
    showProgress,
    visible,
    now,
    serverNow,
    syncError,
    sync: () => check(true),
  }
}
