/* The guest image's download for the browser preview and the review build
   (`api-preview.ts`): an image is published, and a download runs through its
   steps in a few seconds. Never used by the app with its core. */
import type { BrowserUpdateProgress, ImageApi, ImageDownload } from './api-types'

const BYTES = 412_000_000
const CAMOUFOX_BYTES = 312_000_000
const TICK_MS = 120
const STEPS = 30

export function previewImageApi(later: <T>(value: T) => Promise<T>): ImageApi {
  const listeners = new Set<(d: ImageDownload) => void>()
  const browserListeners = new Set<(p: BrowserUpdateProgress) => void>()
  let timer: ReturnType<typeof setInterval> | null = null
  let browserTimer: ReturnType<typeof setInterval> | null = null
  let browserStatus: BrowserUpdateProgress | null = null
  let installedOverride: string | null = null

  const tell = (d: ImageDownload) => { for (const l of listeners) l(d) }
  const stop = (end: ImageDownload) => {
    if (timer) clearInterval(timer)
    timer = null
    tell(end)
  }
  const tellBrowser = (p: BrowserUpdateProgress) => {
    browserStatus = p.state === 'running' ? p : null
    for (const l of browserListeners) l(p)
  }
  const stopBrowser = (end: BrowserUpdateProgress) => {
    if (browserTimer) clearInterval(browserTimer)
    browserTimer = null
    tellBrowser(end)
  }

  return {
    imageOffer: () => later({ current: 'debian-13-20261202t094119z', state: 'available', image: 'debian-13-20261210t071538z', bytes: BYTES, download: null }),
    imageDownload: () => {
      if (!timer) {
        let n = 0
        timer = setInterval(() => {
          n += 1
          if (n > STEPS) stop({ state: 'done', image: 'debian-13-20261210t071538z' })
          else tell({ state: 'running', step: n < STEPS - 2 ? 'download' : n < STEPS ? 'check' : 'import', done: Math.round(BYTES * n / STEPS), total: BYTES })
        }, TICK_MS)
      }
      return later(undefined)
    },
    imageDownloadCancel: () => { if (timer) stop({ state: 'cancelled' }); return later(undefined) },
    onImageDownload: listener => {
      listeners.add(listener)
      return () => { listeners.delete(listener) }
    },
    findLocalImage: () => later(null),
    checkBrowserUpdate: () => later({
      currentTag: installedOverride ?? 'v159.0-beta.43',
      latestTag: 'v159.0-beta.44',
      updateAvailable: installedOverride !== 'v159.0-beta.44',
      releaseName: 'Camoufox v159.0-beta.44',
      publishedAt: '2026-12-10T12:00:00Z',
      releaseNotes: '## What’s Changed\n\n- Updated Firefox base to 159.0\n- Improved WebGL consistency on Linux arm64',
      prerelease: true,
      hasArm64Asset: true,
      assetBytes: CAMOUFOX_BYTES,
      browserInstalledInImage: true,
      overrideInstalled: installedOverride !== null,
      overrideTag: installedOverride,
    }),
    downloadBrowserUpdate: expectedTag => {
      if (!browserTimer) {
        let n = 0
        const tag = expectedTag || 'v159.0-beta.44'
        tellBrowser({ state: 'running', tag, done: 0, total: CAMOUFOX_BYTES })
        browserTimer = setInterval(() => {
          n += 1
          if (n > STEPS) {
            installedOverride = tag
            stopBrowser({ state: 'done', tag, done: CAMOUFOX_BYTES, total: CAMOUFOX_BYTES })
          } else {
            tellBrowser({ state: 'running', tag, done: Math.round(CAMOUFOX_BYTES * n / STEPS), total: CAMOUFOX_BYTES })
          }
        }, TICK_MS)
      }
      return later(undefined)
    },
    cancelBrowserUpdate: () => {
      if (browserTimer) {
        stopBrowser({ state: 'cancelled', tag: 'v159.0-beta.44', done: 0, total: CAMOUFOX_BYTES })
      }
      return later(undefined)
    },
    browserUpdateStatus: () => later(browserStatus),
    onBrowserUpdateProgress: listener => {
      browserListeners.add(listener)
      return () => { browserListeners.delete(listener) }
    },
  }
}
