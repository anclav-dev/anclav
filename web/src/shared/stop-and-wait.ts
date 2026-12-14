/* Requests a clean machine stop and waits until the profile actually reaches
   `stopped` (or `failed`) before running offline-only disk operations such as
   APFS snapshots, restores, or in-place disk encryption. */
import { api } from './api'
import { t } from './i18n'

const DEFAULT_STOP_TIMEOUT_MS = 30_000
const POLL_INTERVAL_MS = 400

function abortError(): DOMException {
  return new DOMException('Aborted', 'AbortError')
}

export async function stopMachineAndWait(
  id: string,
  timeoutMs = DEFAULT_STOP_TIMEOUT_MS,
  signal?: AbortSignal,
): Promise<void> {
  if (signal?.aborted) throw abortError()

  let settled = false
  let awaitingWait = false
  let done!: () => void
  let fail!: (err: unknown) => void
  const waitPromise = new Promise<void>((resolve, reject) => {
    done = resolve
    fail = reject
  })

  const finish = () => {
    if (settled) return
    settled = true
    done()
  }

  const abort = () => {
    if (settled) return
    settled = true
    if (awaitingWait) fail(abortError())
  }

  const stopListening = api.onProfiles(list => {
    const match = list.find(p => p.id === id)
    if (match && (match.state === 'stopped' || match.state === 'failed')) {
      finish()
    }
  })
  signal?.addEventListener('abort', abort, { once: true })

  let pollTimer: number | null = null
  let timeoutTimer: number | null = null

  try {
    await api.stopMachine(id)
    if (signal?.aborted) throw abortError()
    if (settled) return
    const immediate = await api.getProfile(id).catch(() => null)
    if (signal?.aborted) throw abortError()
    if (settled) return
    if (immediate && (immediate.state === 'stopped' || immediate.state === 'failed')) {
      finish()
      return
    }
    pollTimer = window.setInterval(() => {
      void api.getProfile(id).then(
        p => {
          if (p.state === 'stopped' || p.state === 'failed') finish()
        },
        () => {},
      )
    }, POLL_INTERVAL_MS)
    timeoutTimer = window.setTimeout(() => {
      if (!settled) {
        settled = true
        fail(new Error(t('Timed out waiting for the machine to stop.')))
      }
    }, timeoutMs)
    awaitingWait = true
    await waitPromise
  } finally {
    stopListening()
    signal?.removeEventListener('abort', abort)
    if (pollTimer !== null) window.clearInterval(pollTimer)
    if (timeoutTimer !== null) window.clearTimeout(timeoutTimer)
  }
}
