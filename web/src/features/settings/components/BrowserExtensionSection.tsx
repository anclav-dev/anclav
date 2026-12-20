/* Settings → Browser extension: one row per browser installed on this
   computer, each in one plain state (works, updating by itself, needs
   repair, not added) with the one action it needs. «Add» sets the local
   helper up, opens the browser at its extensions page (or, when the browser
   cannot be sent there, only the browser with the page's address on the
   clipboard), puts the path to load on the clipboard and shows the browser's
   few steps; the row turns to
   «Works» by itself once the extension talks to anclav. Once added, the
   extension updates itself whenever anclav does. Developer details sit
   under a quiet «More». */
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { AlertCircleIcon, CompassIcon, PuzzleIcon } from 'lucide-react'

import {
  api, errorDetail, errorMessage, type AllowedExtensionId, type AppSettings, type BrowserHostStatus, type CoreApi,
  type NativeHostStatus, type OpenedBrowser,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { Alert, AlertDescription } from '~/shared/ui/alert'
import { InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { SettingsFooter, SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsGroupSkeleton } from '~/shared/ui/skeleton'
import { Spotlight } from '~/shared/ui/spotlight'
import { showToast } from '~/shared/ui/toast'

import {
  extensionState, initialChromeExtensionId, isValidChromeExtensionId, normalizeChromeExtensionId, pathToLoad,
  shortBrowserLabel, shownBrowsers,
} from './browser-extension'
import { BrowserExtensionDetails } from './BrowserExtensionDetails'
import { BrowserExtensionRow } from './BrowserExtensionRow'
import type { AddGuide } from './BrowserExtensionSteps'
import { TemporaryPlaceNote } from './TemporaryPlaceNote'

export type BrowserExtensionOps = Pick<
  CoreApi,
  | 'nativeHostStatus' | 'installNativeHost' | 'uninstallNativeHost' | 'revealExtensionFolder' | 'openBrowserExtensions'
  | 'browserIcons' | 'clipboardWrite'
>

/** The browsers' icons by their `browserIcons`, kept for the app's run: they
 *  are drawn from the installed apps once. */
const ICONS = new WeakMap<BrowserExtensionOps['browserIcons'], Promise<Map<string, string>>>()

function iconsOf(ops: BrowserExtensionOps): Promise<Map<string, string>> {
  let icons = ICONS.get(ops.browserIcons)
  if (!icons) {
    icons = ops.browserIcons().then(list => new Map(list.map(i => [i.id, i.iconDataUrl])), () => new Map())
    ICONS.set(ops.browserIcons, icons)
  }
  return icons
}

/** The installed browsers' icons; `null` while they load. */
function useBrowserIcons(ops: BrowserExtensionOps): Map<string, string> | null {
  const [icons, setIcons] = useState<Map<string, string> | null>(null)
  useEffect(() => {
    let cancelled = false
    void iconsOf(ops).then(found => { if (!cancelled) setIcons(found) })
    return () => { cancelled = true }
  }, [ops])
  return icons
}

/** How often the page looks whether the extension being added has talked to anclav yet. */
export const ADD_WATCH_MS = 2000
/** Client-side safety timeout so an unexpected OS stall never spins forever. */
export const OPEN_TIMEOUT_MS = 25_000

/** Races `openBrowserExtensions` against a client-side safety timeout and manual abort. */
function openWithTimeout(
  ops: BrowserExtensionOps,
  browserId: string,
  timeoutMs: number,
  onAbort: (abort: () => void) => void,
): Promise<OpenedBrowser | 'failed' | 'cancelled'> {
  return new Promise(resolve => {
    let settled = false
    const finish = (outcome: OpenedBrowser | 'failed' | 'cancelled') => {
      if (settled) return
      settled = true
      window.clearTimeout(timer)
      resolve(outcome)
    }
    const timer = window.setTimeout(() => finish('failed'), timeoutMs)
    onAbort(() => finish('cancelled'))
    ops.openBrowserExtensions(browserId).then(finish, () => finish('failed'))
  })
}

function ExtensionErrorNote({ actionError }: { actionError: unknown }) {
  const detail = errorDetail(actionError)
  return (
    <SettingsNote>
      <Alert variant="error">
        <AlertCircleIcon />
        <AlertDescription>
          <span className="flex flex-wrap items-center gap-x-2">
            {errorMessage(actionError)}
            {detail !== null ? (
              <InlineButton onClick={() => { void navigator.clipboard.writeText(detail).catch(() => {}) }}>
                {t('Copy details')}
              </InlineButton>
            ) : null}
          </span>
        </AlertDescription>
      </Alert>
    </SettingsNote>
  )
}

function ExtensionFooter({ cliReady, anyWorking }: { cliReady: boolean; anyWorking: boolean }) {
  if (cliReady && !anyWorking) return null
  return (
    <SettingsFooter>
      {cliReady ? (
        <span className="text-xs text-muted-foreground">
          {t('Click the anclav icon in your browser toolbar to transfer a session.')}
        </span>
      ) : (
        <span className="text-xs text-warning-foreground">
          {t('The anclav CLI binary is missing. Reinstall the app before installing the helper.')}
        </span>
      )}
    </SettingsFooter>
  )
}

function NoBrowserRow() {
  return (
    <SettingsRow
      icon={<CompassIcon />}
      title={t('No supported browser found')}
      description={t('The extension works in Chrome, Brave, Chromium and Firefox.')}
    />
  )
}

/** Why no browser's extension can be added or repaired now; null when it can. */
function blockedReason(status: NativeHostStatus, chromeId: string): string | null {
  if (!status.cliReady) return t('The anclav command line is missing: reinstall the app')
  if (!status.extensionAvailable) return t('The extension’s files are missing: reinstall the app')
  if (!isValidChromeExtensionId(chromeId)) return t('Fix the Chrome extension ID under «More» first')
  return null
}

/** Copies `text` through the core (it works while another app is in front);
 *  `true` when it is on the clipboard. */
function copyText(ops: BrowserExtensionOps, text: string): Promise<boolean> {
  return ops.clipboardWrite(text).then(() => true, () => false)
}

/** Watches, while the person adds the extension, until it has talked to anclav. */
function useAddWatch(
  ops: BrowserExtensionOps,
  guide: AddGuide | null,
  onStatus: (next: NativeHostStatus) => void,
  onDone: () => void,
  watchMs = ADD_WATCH_MS,
) {
  useEffect(() => {
    if (guide === null) return
    let cancelled = false
    let inFlight = false
    const timer = window.setInterval(() => {
      if (cancelled || inFlight) return
      inFlight = true
      ops.nativeHostStatus().then(next => {
        if (cancelled) return
        onStatus(next)
        const browser = next.browsers.find(b => b.id === guide.browser)
        const state = browser ? extensionState(browser, next) : 'notAdded'
        if (browser && (state === 'working' || state === 'updating')) {
          cancelled = true
          window.clearInterval(timer)
          onDone()
          showToast(t('The extension is in {browser}', { browser: shortBrowserLabel(browser) }), 'success')
        }
      }, () => {}).finally(() => { inFlight = false })
    }, watchMs)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [ops, guide, onStatus, onDone, watchMs])
}

/** Loads native-host status and initializes the editable Chrome ID once. */
function useNativeHostLoad(ops: BrowserExtensionOps) {
  const [status, setStatus] = useState<NativeHostStatus | null>(null)
  const [loadError, setLoadError] = useState<unknown>(null)
  const [reloadTick, setReloadTick] = useState(0)
  const [chromeId, setChromeId] = useState('')
  const chromeIdSet = useRef(false)
  useEffect(() => {
    let cancelled = false
    ops.nativeHostStatus().then(next => {
      if (cancelled) return
      setStatus(next)
      if (!chromeIdSet.current) {
        setChromeId(initialChromeExtensionId(next))
        chromeIdSet.current = true
      }
    }, err => { if (!cancelled) setLoadError(err) })
    return () => { cancelled = true }
  }, [ops, reloadTick])
  return {
    status, setStatus, loadError, chromeId,
    setChromeId: (value: string) => { chromeIdSet.current = true; setChromeId(value) },
    retry: () => { setLoadError(null); setReloadTick(n => n + 1) },
  }
}

/** The section's state and what it does, kept apart from how it looks. */
function useExtensionSetup(ops: BrowserExtensionOps, openTimeoutMs: number, addWatchMs: number) {
  const { status, setStatus, loadError, chromeId, setChromeId: updateChromeId, retry } = useNativeHostLoad(ops)
  const [busy, setBusy] = useState<string | null>(null)
  const [actionError, setActionError] = useState<unknown>(null)
  const [revealing, setRevealing] = useState(false)
  const [guide, setGuide] = useState<AddGuide | null>(null)
  const endGuide = useCallback(() => setGuide(null), [])
  const runGenRef = useRef(0)
  const openGenRef = useRef(0)
  const abortOpenRef = useRef<(() => void) | null>(null)

  useEffect(() => () => {
    openGenRef.current += 1
    runGenRef.current += 1
    abortOpenRef.current?.()
    abortOpenRef.current = null
  }, [])
  useAddWatch(ops, guide, setStatus, endGuide, addWatchMs)

  const run = async (key: string, work: () => Promise<void>) => {
    if (busy !== null) return
    const gen = ++runGenRef.current
    setBusy(key)
    setActionError(null)
    try { await work() } catch (err) {
      if (runGenRef.current === gen) setActionError(err)
    } finally {
      if (runGenRef.current === gen) setBusy(null)
    }
  }
  const cancelOpen = () => {
    openGenRef.current += 1
    runGenRef.current += 1
    abortOpenRef.current?.()
    abortOpenRef.current = null
    setBusy(null)
    setGuide(null)
  }
  /** Opens `browser` at its page and shows the steps for how far it got. At
   *  the page the path is what the person pastes next; otherwise the page's
   *  address is. */
  const openAndGuide = async (browser: BrowserHostStatus, next: NativeHostStatus) => {
    const gen = ++openGenRef.current
    abortOpenRef.current?.()
    abortOpenRef.current = null
    setGuide({ browser: browser.id, opened: 'opening', copied: null })
    const opened = await openWithTimeout(ops, browser.id, openTimeoutMs, abort => { abortOpenRef.current = abort })
    if (openGenRef.current !== gen || opened === 'cancelled') return
    abortOpenRef.current = null
    const path = pathToLoad(browser, next)
    const copied = opened === 'page'
      ? (path !== null && await copyText(ops, path) ? 'path' : null)
      : (await copyText(ops, browser.extensionsPage) ? 'page' : null)
    if (openGenRef.current !== gen) return
    setGuide({ browser: browser.id, opened, copied })
  }
  const install = async () => {
    const next = await ops.installNativeHost(normalizeChromeExtensionId(chromeId), null)
    setStatus(next)
    return next
  }

  return {
    status, loadError, chromeId, busy, actionError, revealing, guide, cancelOpen, retry,
    setChromeId: (value: string) => { updateChromeId(value); setActionError(null) },
    add: (browser: BrowserHostStatus) => run(browser.id, async () => {
      await openAndGuide(browser, await install())
    }),
    repair: (browser: BrowserHostStatus) => run(browser.id, async () => {
      await install()
      showToast(t('{browser} can reach anclav again', { browser: shortBrowserLabel(browser) }), 'success')
    }),
    applyChromeId: () => run('chromeId', async () => {
      await install()
      showToast(t('Browser extension helper installed'), 'success')
    }),
    /** Writes the manifests again without `entry`: a Chrome id goes back to
     *  anclav's own, a Firefox id set from the command line is not asked for. */
    removeId: (entry: AllowedExtensionId) => run('removeId', async () => {
      const chrome = entry.kind === 'chrome' && normalizeChromeExtensionId(chromeId) === entry.id ? null : normalizeChromeExtensionId(chromeId)
      if (chrome === null) updateChromeId(status?.defaultExtensionId ?? '')
      setStatus(await ops.installNativeHost(chrome, null))
      showToast(t('Extension ID removed'), 'success')
    }),
    remove: () => run('remove', async () => {
      setStatus(await ops.uninstallNativeHost())
      setGuide(null)
      showToast(t('Browser extension helper uninstalled'), 'success')
    }),
    copyPath: (path: string) => {
      void copyText(ops, path).then(ok => { if (ok) showToast(t('Path copied'), 'success') })
    },
    copyPage: (browser: BrowserHostStatus) => {
      void copyText(ops, browser.extensionsPage).then(ok => { if (ok) showToast(t('Address copied'), 'success') })
    },
    openPage: (browser: BrowserHostStatus) => {
      if (status) void openAndGuide(browser, status)
    },
    reveal: () => {
      setRevealing(true)
      ops.revealExtensionFolder().catch(showError).finally(() => setRevealing(false))
    },
  }
}

export function BrowserExtensionSection({ ops = api, layoutReady = true, ssh, openTimeoutMs = OPEN_TIMEOUT_MS, addWatchMs = ADD_WATCH_MS }: {
  ops?: BrowserExtensionOps
  /** True once sibling sections above this card have settled, so spotlight scroll lands cleanly. */
  layoutReady?: boolean
  ssh?: AppSettings['ssh']
  /** Override for deterministic timeout unit tests; defaults to `OPEN_TIMEOUT_MS`. */
  openTimeoutMs?: number
  /** Override for deterministic add-watch polling tests; defaults to `ADD_WATCH_MS`. */
  addWatchMs?: number
}) {
  const s = useExtensionSetup(ops, openTimeoutMs, addWatchMs)
  const icons = useBrowserIcons(ops)
  const { status } = s

  if (status === null && s.loadError === null) {
    return <SettingsGroupSkeleton rows={2} title description control="button" label={t('Loading the settings')} />
  }
  if (status === null) {
    return (
      <div className="flex flex-col items-start gap-2 text-sm">
        <span className="text-foreground">{t("Couldn't load the settings")}</span>
        <span className="text-xs text-muted-foreground">{errorMessage(s.loadError)}</span>
        <InlineButton tone="muted" onClick={s.retry}>{t('Retry')}</InlineButton>
      </div>
    )
  }

  const blocked = blockedReason(status, s.chromeId)
  const browsers = shownBrowsers(status)
  const anyWorking = browsers.some(b => extensionState(b, status) === 'working')
  const rows: ReactNode = browsers.length === 0 ? <NoBrowserRow /> : browsers.map(browser => (
    <BrowserExtensionRow
      key={browser.id}
      browser={browser}
      icon={icons === null ? undefined : (icons.get(browser.id) ?? null)}
      state={extensionState(browser, status)}
      busy={s.busy === browser.id}
      disabled={s.busy !== null || blocked !== null}
      blocked={blocked}
      guide={s.guide?.browser === browser.id ? s.guide : null}
      path={pathToLoad(browser, status)}
      onAdd={() => { void s.add(browser) }}
      onRepair={() => { void s.repair(browser) }}
      onCopy={() => { const path = pathToLoad(browser, status); if (path) s.copyPath(path) }}
      onCopyPage={() => s.copyPage(browser)}
      onOpen={() => s.openPage(browser)}
      onCancel={s.cancelOpen}
    />
  ))

  return (
    <Spotlight target="settings:browser-extension" ready={layoutReady}>
      <SettingsSection title={t('Browser extension')} icon={<PuzzleIcon aria-hidden />}>
        {rows}
        <TemporaryPlaceNote ssh={ssh} />
        {s.actionError !== null ? <ExtensionErrorNote actionError={s.actionError} /> : null}
        <ExtensionFooter cliReady={status.cliReady} anyWorking={anyWorking} />
        <BrowserExtensionDetails
          status={status}
          chromeId={s.chromeId}
          busy={s.busy !== null}
          revealing={s.revealing}
          onChromeIdChange={s.setChromeId}
          onApplyChromeId={() => { void s.applyChromeId() }}
          onRemoveId={entry => { void s.removeId(entry) }}
          onReveal={s.reveal}
          onRemove={() => { void s.remove() }}
        />
      </SettingsSection>
    </Spotlight>
  )
}
