/* Settings → Guest image → Camoufox browser update checker: up-to-date state,
   clearing stale results when currentVersion changes, update available +
   changelog dialog (`VisibleText` on remote tag/name/lines, no HTML injection,
   lifted shared image download state) and typed `CoreError` handling. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState } from 'react'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { act } from 'react'
import { CoreError } from '../src/shared/core-errors.ts'
import type { BrowserUpdateCheck, BrowserUpdateProgress } from '../src/shared/api-types-image.ts'
import type { ImageDownloadState } from '../src/features/image/use-image-download.ts'
import { ImageUpdateRow } from '../src/features/image/ImageUpdateRow.tsx'
import { BrowserUpdateRow } from '../src/features/settings/components/BrowserUpdateRow.tsx'
import { browserDownloadLine } from '../src/features/settings/components/use-browser-update.ts'

const UP_TO_DATE: BrowserUpdateCheck = {
  currentTag: 'v159.0-beta.43',
  latestTag: 'v159.0-beta.43',
  updateAvailable: false,
  releaseName: 'Camoufox v159.0-beta.43',
  publishedAt: '2026-12-01T10:00:00Z',
  releaseNotes: 'Current release',
  prerelease: true,
  hasArm64Asset: true,
  browserInstalledInImage: true,
}

const UPDATE_AVAILABLE: BrowserUpdateCheck = {
  currentTag: 'v159.0-beta.43',
  latestTag: 'v159.0-beta.44\u200B',
  updateAvailable: true,
  releaseName: 'Camoufox \u202Ev159.0-beta.44',
  publishedAt: '2026-12-10T12:00:00Z',
  releaseNotes: '- Fixed WebGL on arm64\r\n- <img src=x onerror=alert(1)> \u200Bescaped',
  prerelease: true,
  hasArm64Asset: false,
  browserInstalledInImage: true,
}

describe('Camoufox browser update row', () => {
  it('shows pinned version, up-to-date status, and clears stale result when currentVersion changes', async () => {
    const Harness = () => {
      const [ver, setVer] = useState('v159.0-beta.43')
      return h('div', null,
        h('button', { onClick: () => setVer('v159.0-beta.44') }, 'Install newer'),
        h(BrowserUpdateRow, {
          currentVersion: ver,
          onImageInstalled: () => {},
          checkRelease: () => Promise.resolve(UP_TO_DATE),
        }))
    }
    renderUi(h(Harness))
    assert.ok(screen.getByText('v159.0-beta.43'))
    assert.ok(screen.getByText('Checks GitHub Releases directly from this computer.'))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    assert.ok(await screen.findByText('Up to date · v159.0-beta.43'))
    assert.equal(screen.queryByRole('button', { name: 'View changelog' }), null)

    // After an image install bumps currentVersion, stale check result resets cleanly.
    await userClick(screen.getByRole('button', { name: 'Install newer' }))
    assert.equal(screen.queryByText('Up to date · v159.0-beta.43'), null)
    assert.ok(screen.getByText('v159.0-beta.44'))
  })

  it('renders untrusted remote fields through VisibleText and shares lifted imageDownload state', async () => {
    let askCount = 0
    let startCount = 0
    const shared: ImageDownloadState = {
      offer: { current: 'img-1', state: 'available', image: 'img-2', bytes: 412_000_000, download: null },
      failure: null,
      asking: false,
      download: null,
      ask: () => { askCount += 1 },
      start: () => { startCount += 1 },
      cancel: () => {},
    }
    renderUi(h('div', null,
      h(ImageUpdateRow, { onInstalled: () => {}, download: shared }),
      h(BrowserUpdateRow, {
        currentVersion: 'v159.0-beta.43',
        onImageInstalled: () => {},
        imageDownload: shared,
        checkRelease: () => Promise.resolve(UPDATE_AVAILABLE),
      }),
    ))
    // ImageUpdateRow reflects the lifted `available` offer before the dialog opens.
    assert.ok(screen.getByRole('button', { name: /^Download 412/ }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    assert.ok(await screen.findByRole('button', { name: 'View changelog' }))
    // Zero-width space in latestTag is exposed as a hidden-char mark on the row badge.
    assert.ok(document.querySelector('[data-slot="hidden-char"]'), 'hidden char exposed in badge')

    await userClick(screen.getByRole('button', { name: 'View changelog' }))
    assert.ok(await screen.findByText('Pre-release'))
    assert.ok(screen.getByText('Published 2026-12-10'))
    assert.ok(screen.getByText(/Fixed WebGL on arm64/))
    assert.ok(screen.getByText(/<img src=x onerror=alert\(1\)>/))
    assert.equal(document.querySelector('img'), null, 'release notes never inject HTML')
    // Hidden chars in releaseName (U+202E), latestTag (U+200B), and releaseNotes (U+200B) all render marks.
    const hiddenMarks = [...document.querySelectorAll('[data-slot="hidden-char"]')].map(el => el.textContent)
    assert.ok(hiddenMarks.includes('U+202E'), `expected bidi override mark, got ${hiddenMarks.join(',')}`)
    assert.ok(hiddenMarks.includes('U+200B'), `expected zero-width mark, got ${hiddenMarks.join(',')}`)
    assert.ok(screen.getAllByText('A Linux arm64 asset is not attached to this release yet.').length >= 1)

    // Dialog reflects the same lifted `available` offer and triggers the shared `start`.
    await userClick(screen.getByRole('button', { name: /^Download 412/ }))
    assert.equal(startCount, 1)
    assert.equal(askCount, 0)
  })

  it('surfaces typed CoreError messages cleanly and allows retrying', async () => {
    let calls = 0
    const rateLimited = new CoreError({
      kind: 'failed',
      code: 'browserUpdate',
      params: { why: 'rateLimited' },
    })
    renderUi(h(BrowserUpdateRow, {
      currentVersion: 'v159.0-beta.43',
      onImageInstalled: () => {},
      checkRelease: () => {
        calls += 1
        return calls === 1 ? Promise.reject(rateLimited) : Promise.resolve(UP_TO_DATE)
      },
    }))
    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    assert.ok(await screen.findByText('GitHub Releases rate limit reached. Try again in a few minutes.'))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('Up to date · v159.0-beta.43')))
  })

  it('shows 1-click Download & install button, live progress, cancel, and completion refresh', async () => {
    const listeners = new Set<(p: BrowserUpdateProgress) => void>()
    const emit = (p: BrowserUpdateProgress) => { act(() => { for (const l of listeners) l(p) }) }
    let downloadCalls = 0
    const receivedTags: Array<string | undefined> = []
    let cancelCalls = 0
    let installedCalls = 0
    let activeStatus: BrowserUpdateProgress | null = null

    const downloadable: BrowserUpdateCheck = {
      ...UPDATE_AVAILABLE,
      latestTag: 'v159.0-beta.44',
      releaseName: 'Camoufox v159.0-beta.44',
      hasArm64Asset: true,
      assetBytes: 300_000_000,
    }

    renderUi(h(BrowserUpdateRow, {
      currentVersion: 'v159.0-beta.43',
      browserInstalledInImage: true,
      onImageInstalled: () => { installedCalls += 1 },
      checkRelease: () => Promise.resolve(downloadable),
      downloadUpdate: expectedTag => {
        downloadCalls += 1
        receivedTags.push(expectedTag)
        // Mirror core behavior: active status is Running immediately with zero gap.
        activeStatus = { state: 'running', tag: expectedTag ?? '', done: 0, total: 0 }
        return Promise.resolve()
      },
      cancelDownload: () => { cancelCalls += 1; activeStatus = null; return Promise.resolve() },
      getDownloadStatus: () => Promise.resolve(activeStatus),
      onProgress: l => { listeners.add(l); return () => { listeners.delete(l) } },
    }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    const dlBtn = await screen.findByRole('button', { name: 'Download & install' })
    assert.ok(dlBtn, 'Download & install button is visible right in the main row')
    assert.ok(screen.getByRole('button', { name: 'View changelog' }))

    // Click Download & install: immediately hydrates Running state without waiting for bytes.
    await userClick(dlBtn)
    assert.equal(downloadCalls, 1)
    assert.deepEqual(receivedTags, ['v159.0-beta.44'])
    assert.ok(await screen.findByText('Downloading Isolated Browser v159.0-beta.44…'))
    assert.ok(screen.getByRole('button', { name: 'Cancel' }))

    emit({ state: 'running', tag: 'v159.0-beta.44', done: 150_000_000, total: 300_000_000 })
    assert.ok(await screen.findByText(/Downloading Isolated Browser v159\.0-beta\.44/))
    assert.ok(screen.getByRole('progressbar', { name: 'Isolated Browser download' }))

    // Cancel invokes cancelDownload and restores Download & install.
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.equal(cancelCalls, 1)
    emit({ state: 'cancelled', tag: 'v159.0-beta.44', done: 150_000_000, total: 300_000_000 })
    assert.ok(await screen.findByText('The Isolated Browser download was cancelled.'))
    assert.ok(screen.getByRole('button', { name: 'Download & install' }))

    // Start again from changelog dialog footer and finish cleanly without abrupt unmount.
    await userClick(screen.getByRole('button', { name: 'View changelog' }))
    const dialog = await screen.findByRole('dialog')
    const dialogDownloadBtn = screen.getByRole('button', { name: 'Download & install' })
    assert.ok(dialog.contains(dialogDownloadBtn), 'Download & install is shown in dialog footer')
    await userClick(dialogDownloadBtn)
    assert.equal(downloadCalls, 2)

    activeStatus = null
    emit({ state: 'done', tag: 'v159.0-beta.44', done: 300_000_000, total: 300_000_000 })
    assert.equal(installedCalls, 1)
    // Dialog remains mounted & open with crisp installed confirmation + Close button (no Download & install).
    const openDialog = await screen.findByRole('dialog')
    assert.ok(openDialog, 'changelog dialog stays mounted and open on completion')
    assert.ok(openDialog.textContent?.includes('Up to date · v159.0-beta.44'))
    assert.ok(openDialog.textContent?.includes('will be used the next time a machine starts'))
    assert.equal(screen.queryByRole('button', { name: 'Download & install' }), null)
    const closeBtn = screen.getAllByRole('button', { name: 'Close' }).find(el => el.textContent === 'Close')
    assert.ok(closeBtn && openDialog.contains(closeBtn), 'Close button is rendered in dialog footer')
    await userClick(closeBtn)
    await waitFor(() => assert.equal(screen.queryByRole('dialog'), null))
    assert.ok(screen.getByText(/Up to date · v159\.0-beta\.44/))
    assert.equal(browserDownloadLine({ state: 'running', tag: '', done: 0, total: 0 }), 'Downloading…')
  })

  it('shows typed error + Retry on download failure and image-pending note when no browser layer', async () => {
    const listeners = new Set<(p: BrowserUpdateProgress) => void>()
    const emit = (p: BrowserUpdateProgress) => { act(() => { for (const l of listeners) l(p) }) }
    let downloadCalls = 0

    const noLayerRelease: BrowserUpdateCheck = {
      ...UPDATE_AVAILABLE,
      latestTag: 'v159.0-beta.44',
      hasArm64Asset: true,
      browserInstalledInImage: false,
    }

    renderUi(h(BrowserUpdateRow, {
      currentVersion: 'v159.0-beta.43',
      browserInstalledInImage: false,
      onImageInstalled: () => {},
      checkRelease: () => Promise.resolve(noLayerRelease),
      downloadUpdate: () => { downloadCalls += 1; return Promise.resolve() },
      cancelDownload: () => Promise.resolve(),
      getDownloadStatus: () => Promise.resolve(null),
      onProgress: l => { listeners.add(l); return () => { listeners.delete(l) } },
    }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await userClick(await screen.findByRole('button', { name: 'Download & install' }))
    emit({
      state: 'failed',
      tag: 'v159.0-beta.44',
      done: 10_000,
      total: 300_000_000,
      error: { kind: 'failed', code: 'browserUpdate', params: { why: 'checksumMismatch' } },
    })
    assert.ok(await screen.findByText('The downloaded Isolated Browser package failed its checksum check and was not used.'))
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.equal(downloadCalls, 2)

    emit({ state: 'done', tag: 'v159.0-beta.44', done: 300_000_000, total: 300_000_000 })
    assert.ok(await screen.findByText(/once a VM runtime with the Browser component is installed/))
  })
})
