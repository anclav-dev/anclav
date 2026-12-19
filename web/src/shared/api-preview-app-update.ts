/* Simulated in-app desktop update flow for the browser preview (`api-preview.ts`). */
import type { AppUpdateProgress } from './api-types'

const appUpdateListeners = new Set<(p: AppUpdateProgress) => void>()
let appUpdateProgress: AppUpdateProgress = { state: 'idle' }
let previewUpdateTimer: ReturnType<typeof setInterval> | null = null

function emitPreviewAppUpdate(next: AppUpdateProgress) {
  appUpdateProgress = next
  for (const l of appUpdateListeners) l(next)
}

function hasPreviewUpdateFlag(): boolean {
  return typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('preview-update') === '1'
}

export function previewAppUpdateApi(later: <T>(value: T) => Promise<T>, currentVersion: string) {
  return {
    checkAppUpdate: () => {
      if (hasPreviewUpdateFlag()) {
        return later({
          currentVersion,
          latestVersion: '0.1.1',
          updateAvailable: true,
          releaseUrl: 'https://github.com/anclav-dev/anclav/releases/tag/v0.1.1',
          publishedAt: '2026-12-15T10:00:00Z',
          canInstall: true,
          downloadBytes: 39_400_000,
          notes: 'Signed 1-click in-app updates, faster browser scrolling, and lower idle memory usage.',
        })
      }
      return later({
        currentVersion,
        latestVersion: currentVersion,
        updateAvailable: false,
        releaseUrl: `https://github.com/anclav-dev/anclav/releases/tag/v${currentVersion}`,
        canInstall: false,
      })
    },
    appUpdateStatus: () => later(appUpdateProgress),
    downloadAppUpdate: () => {
      if (previewUpdateTimer !== null) clearInterval(previewUpdateTimer)
      const total = 39_400_000
      let step = 0
      emitPreviewAppUpdate({ state: 'downloading', version: '0.1.1', done: 0, total })
      previewUpdateTimer = setInterval(() => {
        step += 1
        if (step <= 4) {
          emitPreviewAppUpdate({ state: 'downloading', version: '0.1.1', done: Math.round((total * step) / 4), total })
        } else if (step === 5) {
          emitPreviewAppUpdate({ state: 'verifying', version: '0.1.1' })
        } else {
          if (previewUpdateTimer !== null) clearInterval(previewUpdateTimer)
          previewUpdateTimer = null
          emitPreviewAppUpdate({ state: 'ready', version: '0.1.1' })
        }
      }, 260)
      return later(undefined)
    },
    cancelAppUpdate: () => {
      if (previewUpdateTimer !== null) clearInterval(previewUpdateTimer)
      previewUpdateTimer = null
      emitPreviewAppUpdate({ state: 'cancelled' })
      return later(undefined)
    },
    installAppUpdate: () => {
      emitPreviewAppUpdate({ state: 'idle' })
      return later(undefined)
    },
    onAppUpdate(listener: (p: AppUpdateProgress) => void) {
      appUpdateListeners.add(listener)
      return () => { appUpdateListeners.delete(listener) }
    },
  }
}
