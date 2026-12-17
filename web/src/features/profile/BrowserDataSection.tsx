/* The «Browser» tab's «Data» (ADR 0013): live cookie export (works even while
   the browser is open), previewed cookie import with domain selection and
   fingerprint alignment, host-side browser & device fingerprint copy (works
   even while stopped), data clearing, and the fingerprint check page. */
import { useEffect, useState, type ReactNode } from 'react'
import { CookieIcon, CopyIcon, DatabaseIcon, EraserIcon, ScanSearchIcon } from 'lucide-react'

import {
  api, type BrowserSettingsView, type ClearKind, type CookieImportPreview,
} from '~/shared/api'
import { showCheckInProfileBrowser } from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { startMachineWithCheck } from '~/shared/start-resources'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { showToast } from '~/shared/ui/toast'

import { CookieExportDialog } from './CookieExportDialog'
import { CookieImportDialog } from './CookieImportDialog'

const CLEAR: { kinds: ClearKind[]; label: () => string; hint: () => string }[] = [
  { kinds: ['cookies'], label: () => t('Cookies'), hint: () => t('Signs you out of sites') },
  { kinds: ['cache'], label: () => t('Cache'), hint: () => t('Saved copies of pages; sign-ins stay') },
  { kinds: ['site_data'], label: () => t('Site data'), hint: () => t('What sites keep besides cookies, such as settings') },
  { kinds: ['history'], label: () => t('History and tabs'), hint: () => t('Visited pages and the tabs that are open') },
]

function useLiveBrowserRunning(id: string, initial: boolean): boolean {
  const [live, setLive] = useState<{ id: string; base: boolean; running: boolean }>({
    id, base: initial, running: initial,
  })
  if (live.id !== id || live.base !== initial) {
    setLive({ id, base: initial, running: initial })
  }
  useEffect(() => api.onBrowserState(s => {
    if (s.id === id) setLive(prev => ({ ...prev, running: s.run !== null }))
  }), [id])
  return live.running
}

export function BrowserDataSection({ id, running, browserRunning, onView }: {
  id: string
  running: boolean
  browserRunning: boolean
  onView: (view: BrowserSettingsView) => void
}) {
  const liveBrowserRunning = useLiveBrowserRunning(id, browserRunning)
  const [busy, setBusy] = useState<string | null>(null)
  const [clearing, setClearing] = useState<{ kinds: ClearKind[]; label: string } | null>(null)
  const [importPreview, setImportPreview] = useState<CookieImportPreview | null>(null)
  const [exportOpen, setExportOpen] = useState(false)
  const [starting, setStarting] = useState(false)

  const startMachine = () => {
    setStarting(true)
    startMachineWithCheck(id).catch(showError).finally(() => setStarting(false))
  }

  const run = <T,>(what: string, work: () => Promise<T>, done: (value: T) => void) => {
    setBusy(what)
    work().then(done, (e: unknown) => showError(e)).finally(() => setBusy(null))
  }

  const startImport = () => run(
    'import',
    () => api.previewCookieImport(id, t('Cookies to add to the browser')),
    preview => { if (preview) setImportPreview(preview) },
  )

  const copyDeviceInfo = () => run(
    'copy-info',
    () => api.copyBrowserExport(id, null, null, null, null, true),
    () => showToast(t('Browser & device info copied')),
  )

  // Always pass closeBrowserIfOpen = true; backend close_and_wait is a no-op if already closed.
  const clear = (kinds: ClearKind[]) => run(
    'clear',
    () => api.clearBrowserData(id, kinds, true),
    () => showToast(t('Cleared')),
  )

  const spin = (what: string) => (busy === what ? <Spinner /> : null)

  return (
    <SettingsSection
      title={t('Data')}
      icon={<DatabaseIcon aria-hidden />}
      headerAction={!running ? (
        <StartButton size="xs" variant="outline" busy={starting} disabled={starting} onClick={startMachine}>
          {t('Start machine')}
        </StartButton>
      ) : undefined}
    >
      <SettingsRow
        title={t('Cookies')}
        icon={<CookieIcon />}
        description={!running ? t('Start the machine to import or export browser cookies.') : undefined}
        control={<>
          <Button size="sm" variant="outline" disabled={!running || busy !== null} onClick={startImport}>
            {spin('import')}{t('Import…')}
          </Button>
          <Button size="sm" variant="outline" disabled={!running || busy !== null} onClick={() => setExportOpen(true)}>
            {t('Export…')}
          </Button>
        </>}
      />
      <SettingsRow
        title={t('Browser & device info')}
        icon={<CopyIcon />}
        description={t('Copy the resolved browser and device fingerprint without cookies or keys.')}
        control={(
          <Button size="sm" variant="outline" disabled={busy !== null} onClick={copyDeviceInfo}>
            {spin('copy-info')}{t('Copy device & browser info')}
          </Button>
        )}
      />
      <SettingsRow
        title={t('Browser data')}
        icon={<EraserIcon />}
        description={!running ? t('Start the machine to clear browser data.') : undefined}
        control={<ClearDataMenu disabled={!running || busy !== null} spinner={spin('clear')} onPick={setClearing} />}
      />
      <SettingsRow
        title={t('Fingerprint check')}
        icon={<ScanSearchIcon />}
        control={(
          <Button size="sm" variant="outline" onClick={() => showCheckInProfileBrowser(id)}>
            {t('Open the fingerprint check')}
          </Button>
        )}
      />
      <ConfirmDialog
        open={clearing !== null}
        destructive
        title={t('Clear {what}?', { what: clearing?.label.toLowerCase() ?? '' })}
        action={liveBrowserRunning ? t('Close browser and clear') : t('Clear')}
        onClose={() => setClearing(null)}
        onConfirm={() => { if (clearing) clear(clearing.kinds); setClearing(null) }}
      >
        {t('Sites forget what they kept in this browser; signing in may be needed again.')}
        {liveBrowserRunning ? ` ${t('The browser will close briefly while data is cleared.')}` : ''}
      </ConfirmDialog>
      <CookieImportDialog
        profileId={id}
        preview={importPreview}
        browserRunning={liveBrowserRunning}
        onClose={() => setImportPreview(null)}
        onCommitted={onView}
      />
      <CookieExportDialog
        profileId={id}
        open={exportOpen}
        onClose={() => setExportOpen(false)}
      />
    </SettingsSection>
  )
}

function ClearDataMenu({ disabled, spinner, onPick }: {
  disabled: boolean
  spinner: ReactNode
  onPick: (choice: { kinds: ClearKind[]; label: string }) => void
}) {
  return (
    <Menu>
      <MenuTrigger disabled={disabled} render={<Button size="sm" variant="outline" />}>
        {spinner}{t('Clear data…')}
      </MenuTrigger>
      <MenuPopup align="end">
        {CLEAR.map(c => (
          <MenuItem key={c.kinds[0]} hint={c.hint()} onClick={() => onPick({ kinds: c.kinds, label: c.label() })}>
            {c.label()}
          </MenuItem>
        ))}
        <MenuSeparator />
        <MenuItem onClick={() => onPick({ kinds: CLEAR.flatMap(c => c.kinds), label: t('All data') })}>
          {t('All data')}
        </MenuItem>
      </MenuPopup>
    </Menu>
  )
}
