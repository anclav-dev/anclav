/* Settings → Browser extension: single unified section for loading the local
   extension, connecting the Native Messaging helper, and viewing browser
   connection status across Chrome, Brave, Chromium, and Firefox. */
import { useEffect, useRef, useState } from 'react'
import { AlertCircleIcon, ChevronRightIcon, FolderOpenIcon, GlobeIcon, PuzzleIcon } from 'lucide-react'

import {
  api, errorDetail, errorMessage, type BrowserHostStatus, type CoreApi, type NativeHostStatus,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { Alert, AlertDescription } from '~/shared/ui/alert'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { Input } from '~/shared/ui/input'
import { SettingsFooter, SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { Spotlight } from '~/shared/ui/spotlight'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  browserDotTone,
  initialChromeExtensionId,
  isValidChromeExtensionId,
  normalizeChromeExtensionId,
  shortBrowserLabel,
} from './browser-extension'

export type BrowserExtensionOps = Pick<
  CoreApi,
  'nativeHostStatus' | 'installNativeHost' | 'uninstallNativeHost' | 'revealExtensionFolder'
>

function StepBadge({ step }: { step: number }) {
  return (
    <span className="inline-flex size-4 items-center justify-center rounded-xs bg-accent font-sans text-3xs font-medium text-foreground tabular-nums">
      {step}
    </span>
  )
}

function BrowserStatusStrip({ browsers }: { browsers: BrowserHostStatus[] }) {
  return (
    <div
      role="list"
      aria-label={t('Browser helper status')}
      className="flex flex-wrap items-center gap-2 ps-6 pt-1 pb-2"
    >
      {browsers.map(browser => {
        const label = shortBrowserLabel(browser)
        const stateText = browser.installed
          ? (browser.validWrapper ? t('Connected', undefined, 'extension') : t('Needs update'))
          : t('Not installed')
        return (
          <div
            key={browser.id}
            role="listitem"
            aria-label={`${label}: ${stateText}`}
            className="inline-flex h-6 items-center gap-1.5 rounded-sm bg-secondary px-2 text-xs"
          >
            <Dot tone={browserDotTone(browser)} />
            <span className={browser.installed ? 'text-foreground' : 'text-muted-foreground'}>
              {label}
            </span>
            {browser.installed && !browser.validWrapper ? (
              <span className="text-2xs text-warning-foreground">{t('Needs update')}</span>
            ) : null}
          </div>
        )
      })}
    </div>
  )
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

function ExtensionFooter({ cliReady, anyInstalled }: { cliReady: boolean; anyInstalled: boolean }) {
  return (
    <SettingsFooter>
      {cliReady ? (
        <div className="flex flex-col gap-0.5 text-xs">
          {anyInstalled ? (
            <span className="text-foreground">
              {t('Click the anclav icon in your browser toolbar to transfer a session.')}
            </span>
          ) : null}
          <span className="text-muted-foreground">
            {t('Connects locally via browser Native Messaging — no open ports.')}
          </span>
        </div>
      ) : (
        <span className="text-xs text-warning-foreground">
          {t('The anclav CLI binary is missing. Reinstall the app before installing the helper.')}
        </span>
      )}
    </SettingsFooter>
  )
}

function ExtensionCard({
  status,
  chromeId,
  busy,
  revealing,
  actionError,
  onChromeIdChange,
  onReveal,
  onInstall,
  onUninstall,
}: {
  status: NativeHostStatus
  chromeId: string
  busy: 'install' | 'uninstall' | null
  revealing: boolean
  actionError: unknown
  onChromeIdChange: (value: string) => void
  onReveal: () => void
  onInstall: () => void
  onUninstall: () => void
}) {
  const [customIdOpen, setCustomIdOpen] = useState(false)
  const anyInstalled = status.browsers.some(b => b.installed)
  const chromeIdInvalid = !isValidChromeExtensionId(chromeId)

  return (
    <SettingsSection
      title={t('Browser extension')}
      icon={<PuzzleIcon aria-hidden />}
      titleAction={<Badge size="sm" variant="secondary" className="ms-1.5">{t('Preview')}</Badge>}
    >
      <SettingsRow
        icon={<StepBadge step={1} />}
        title={t('Load the extension in your browser')}
        description={status.extensionAvailable
          ? t('Open chrome://extensions (Developer mode → Load unpacked). For Firefox, load firefox/manifest.json directly in about:debugging.')
          : t('Extension folder is not available in this build.')}
        status={status.extensionAvailable && status.extensionDisplayPath ? (
          <span className="block max-w-md truncate font-mono text-2xs text-muted-foreground">
            <VisibleText text={status.extensionDisplayPath} />
          </span>
        ) : undefined}
        control={status.extensionAvailable ? (
          <Button size="sm" variant="outline" disabled={revealing} onClick={onReveal}>
            {revealing ? <Spinner /> : <FolderOpenIcon aria-hidden />}
            {t('Reveal folder')}
          </Button>
        ) : null}
      />
      <SettingsRow
        icon={<StepBadge step={2} />}
        title={t('Connect the local helper')}
        description={t('Registers Chrome, Brave, Chromium, and Firefox automatically using the bundled extension ID.')}
        status={chromeIdInvalid ? (
          <span role="alert" className="text-destructive-foreground">
            {t('Enter 32 lowercase letters from a to p, or leave empty.')}
          </span>
        ) : undefined}
        control={(
          <Button
            size="sm"
            variant="default"
            disabled={busy !== null || !status.cliReady || chromeIdInvalid}
            onClick={onInstall}
          >
            {busy === 'install' ? <Spinner /> : null}
            {anyInstalled ? t('Reconnect') : t('Install helper')}
          </Button>
        )}
      >
        <div className="ps-6 pt-1 pb-2">
          <Collapsible open={customIdOpen || chromeIdInvalid} onOpenChange={setCustomIdOpen}>
            <CollapsibleTrigger className="group/fold flex items-center gap-1.5 rounded-md text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
              <ChevronRightIcon aria-hidden
                className="size-3.5 shrink-0 transition-transform duration-hover motion-reduce:transition-none group-data-panel-open/fold:rotate-90" />
              <span>{t('Custom extension ID')}</span>
            </CollapsibleTrigger>
            <CollapsiblePanel>
              <div className="flex flex-col gap-1.5 pt-2">
                <Input
                  font="mono"
                  size="compact"
                  maxLength={64}
                  spellCheck={false}
                  value={chromeId}
                  disabled={busy !== null}
                  aria-label={t('Chrome / Brave extension ID')}
                  aria-invalid={chromeIdInvalid || undefined}
                  placeholder={status.defaultExtensionId ?? 'abcdefghijklmnopabcdefghijklmnop'}
                  className="max-w-72"
                  onChange={e => onChromeIdChange(e.currentTarget.value)}
                  onKeyDown={e => { if (e.key === 'Enter') onInstall() }}
                />
                <span className="text-2xs text-muted-foreground">
                  {t('Only needed if you repackaged the extension with a different key (leave empty for Firefox only).')}
                </span>
              </div>
            </CollapsiblePanel>
          </Collapsible>
        </div>
      </SettingsRow>
      <SettingsRow
        icon={<GlobeIcon />}
        title={t('Connected browsers')}
        control={anyInstalled ? (
          <Button size="xs" variant="destructive-outline" disabled={busy !== null} onClick={onUninstall}>
            {busy === 'uninstall' ? <Spinner /> : null}
            {t('Disconnect')}
          </Button>
        ) : null}
      >
        <BrowserStatusStrip browsers={status.browsers} />
      </SettingsRow>
      {actionError !== null ? <ExtensionErrorNote actionError={actionError} /> : null}
      <ExtensionFooter cliReady={status.cliReady} anyInstalled={anyInstalled} />
    </SettingsSection>
  )
}

export function BrowserExtensionSection({ ops = api, layoutReady = true }: {
  ops?: BrowserExtensionOps
  /** True once sibling sections above this card have settled, so spotlight scroll lands cleanly. */
  layoutReady?: boolean
}) {
  const [status, setStatus] = useState<NativeHostStatus | null>(null)
  const [loadError, setLoadError] = useState<unknown>(null)
  const [loading, setLoading] = useState(true)
  const [reloadTick, setReloadTick] = useState(0)
  const [chromeId, setChromeId] = useState('')
  const chromeIdEditedRef = useRef(false)
  const [busy, setBusy] = useState<'install' | 'uninstall' | null>(null)
  const [actionError, setActionError] = useState<unknown>(null)
  const [revealing, setRevealing] = useState(false)

  useEffect(() => {
    let cancelled = false
    ops.nativeHostStatus().then(
      next => {
        if (cancelled) return
        setStatus(next)
        if (!chromeIdEditedRef.current) {
          setChromeId(initialChromeExtensionId(next))
          chromeIdEditedRef.current = true
        }
        setLoading(false)
      },
      err => {
        if (cancelled) return
        setLoadError(err)
        setLoading(false)
      },
    )
    return () => { cancelled = true }
  }, [ops, reloadTick])

  const retry = () => {
    setLoading(true)
    setLoadError(null)
    setReloadTick(n => n + 1)
  }

  const onInstall = () => {
    if (!status || !status.cliReady || busy !== null || !isValidChromeExtensionId(chromeId)) return
    setBusy('install')
    setActionError(null)
    ops.installNativeHost(normalizeChromeExtensionId(chromeId), null)
      .then(
        next => {
          setStatus(next)
          showToast(t('Browser extension helper installed'), 'success')
        },
        err => { setActionError(err) },
      )
      .finally(() => setBusy(null))
  }

  const onUninstall = () => {
    if (busy !== null) return
    setBusy('uninstall')
    setActionError(null)
    ops.uninstallNativeHost()
      .then(
        next => {
          setStatus(next)
          showToast(t('Browser extension helper uninstalled'), 'success')
        },
        err => { setActionError(err) },
      )
      .finally(() => setBusy(null))
  }

  const onReveal = () => {
    setRevealing(true)
    ops.revealExtensionFolder()
      .catch(err => { showError(err) })
      .finally(() => setRevealing(false))
  }

  if (loading) {
    return (
      <div className="flex flex-col gap-2.5" aria-busy="true" aria-label={t('Loading the settings')}>
        <Skeleton className="ms-4 h-5 w-48" />
        <Skeleton shape="card" className="h-56 w-full" />
      </div>
    )
  }

  if (!status) {
    return (
      <div className="flex flex-col items-start gap-2 text-sm">
        <span className="text-foreground">{t("Couldn't load the settings")}</span>
        <span className="text-xs text-muted-foreground">{errorMessage(loadError)}</span>
        <InlineButton tone="muted" onClick={retry}>{t('Retry')}</InlineButton>
      </div>
    )
  }

  return (
    <Spotlight target="settings:browser-extension" ready={layoutReady}>
      <ExtensionCard
        status={status}
        chromeId={chromeId}
        busy={busy}
        revealing={revealing}
        actionError={actionError}
        onChromeIdChange={value => {
          chromeIdEditedRef.current = true
          setChromeId(value)
          if (actionError !== null) setActionError(null)
        }}
        onReveal={onReveal}
        onInstall={onInstall}
        onUninstall={onUninstall}
      />
    </Spotlight>
  )
}
