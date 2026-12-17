/* Read-only «From this profile's browser» card inside `VaultSection.tsx`.
   Reads Camoufox saved logins on demand; passwords stay masked until explicitly
   revealed, copy with 30s auto-clear, or save to the profile's encrypted Vault. */
import { useCallback, useEffect, useState } from 'react'
import {
  BookmarkPlusIcon, CompassIcon, CopyIcon, DownloadIcon, EllipsisIcon, EyeIcon, EyeOffIcon, LockIcon, RefreshCwIcon,
} from 'lucide-react'

import {
  api, type BrowserLoginRevealed, type BrowserLoginSummary, type BrowserLoginsImportResult, type BrowserLoginsView,
  type VaultEntrySummary,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { INLINE_PAGE_SIZE, slicePage } from '~/shared/lib/pagination'
import { webHost } from '~/shared/lib/web-url'
import { startMachineWithCheck } from '~/shared/start-resources'
import { Button, IconButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { PaginationBar } from '~/shared/ui/pagination'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

/** The site a login is for, as its row names it: the host of its address
 *  without «www.»; the address itself when it is not a web page's. */
function hostOf(origin: string): string {
  return webHost(origin)?.replace(/^www\./, '') || origin
}

function BrowserLoginRow({
  profileId,
  login,
  revealed,
  revealing,
  saving,
  onToggleReveal,
  onCopy,
  onSaveToVault,
}: {
  profileId: string
  login: BrowserLoginSummary
  revealed: BrowserLoginRevealed | null
  revealing: boolean
  saving: boolean
  onToggleReveal: (loginId: string) => void
  onCopy: (loginId: string, field: 'username' | 'password') => void
  onSaveToVault: (loginId: string) => void
}) {
  return (
    <div
      key={`${profileId}-${login.id}`}
      className="flex flex-wrap items-center justify-between gap-3 border-t border-border/60 px-4 py-3 first:border-t-0"
    >
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="truncate text-sm font-medium text-foreground">
          <VisibleText text={hostOf(login.hostname)} />
        </span>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
          {login.username ? (
            <span className="truncate font-mono"><VisibleText text={login.username} /></span>
          ) : null}
          <span className="font-mono">
            {revealed ? <VisibleText text={revealed.password} /> : '••••••'}
          </span>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        <Button size="xs" variant="outline" disabled={saving} onClick={() => onSaveToVault(login.id)}>
          {saving ? <Spinner /> : <BookmarkPlusIcon aria-hidden />}
          {t('Save to Vault')}
        </Button>
        <Menu>
          <MenuTrigger
            render={<IconButton size="icon-xs" variant="ghost-muted" label={t('Browser login actions')} />}
          >
            {revealing ? <Spinner /> : <EllipsisIcon aria-hidden />}
          </MenuTrigger>
          <MenuPopup align="end">
            <MenuItem onClick={() => onCopy(login.id, 'password')}>
              <CopyIcon aria-hidden />
              {t('Copy password')}
            </MenuItem>
            {login.username ? (
              <MenuItem onClick={() => onCopy(login.id, 'username')}>
                <CopyIcon aria-hidden />
                {t('Copy username')}
              </MenuItem>
            ) : null}
            <MenuItem disabled={revealing} onClick={() => onToggleReveal(login.id)}>
              {revealed ? <EyeOffIcon aria-hidden /> : <EyeIcon aria-hidden />}
              {revealed ? t('Hide password') : t('Reveal password')}
            </MenuItem>
          </MenuPopup>
        </Menu>
      </div>
    </div>
  )
}

function showImportOutcomeToast(res: BrowserLoginsImportResult): void {
  if (res.primaryPasswordProtected) {
    showToast(t('This browser has a Primary Password set, so saved logins cannot be read automatically.'))
  } else if (res.imported === 0 && res.limitReached > 0) {
    showToast(t('Vault limit reached ({limit} not imported)', { limit: res.limitReached }))
  } else if (res.imported === 0 && res.duplicates > 0) {
    showToast(t('All logins are already in Vault'))
  } else if (res.imported === 0) {
    showToast(t('No saved logins found in the browser.'))
  } else if (res.limitReached > 0 && res.duplicates > 0) {
    showToast(
      t('Imported {n}, {duplicates} already in Vault, {limit} skipped (vault limit reached)', {
        n: res.imported, duplicates: res.duplicates, limit: res.limitReached,
      }),
      'success',
    )
  } else if (res.limitReached > 0) {
    showToast(t('Imported {n}, {limit} skipped (vault limit reached)', { n: res.imported, limit: res.limitReached }), 'success')
  } else if (res.duplicates > 0) {
    showToast(t('Imported {n}, {skipped} already in Vault', { n: res.imported, skipped: res.duplicates }), 'success')
  } else {
    showToast(t('Imported {n}', { n: res.imported }), 'success')
  }
}

function useBrowserLogins(
  profileId: string,
  machineRunning: boolean,
  onSavedToVault: (entry: VaultEntrySummary) => void,
  onImportedAll: (entries: VaultEntrySummary[]) => void,
) {
  const loadKey = `${profileId}:${machineRunning ? 'run' : 'stop'}`
  const [data, setData] = useState<BrowserLoginsView | null>(null)
  const [loadedKey, setLoadedKey] = useState<string | null>(null)
  const [refreshing, setRefreshing] = useState(false)
  const [revealed, setRevealed] = useState<Record<string, BrowserLoginRevealed>>({})
  const [revealingId, setRevealingId] = useState<string | null>(null)
  const [savingId, setSavingId] = useState<string | null>(null)
  const [importingAll, setImportingAll] = useState(false)

  const load = useCallback(() => {
    setRefreshing(true)
    setRevealed({})
    api.listBrowserLogins(profileId).then(
      res => { setData(res); setLoadedKey(loadKey) },
      (e: unknown) => showError(e),
    ).finally(() => setRefreshing(false))
  }, [profileId, loadKey])

  useEffect(() => {
    let active = true
    api.listBrowserLogins(profileId).then(
      res => { if (active) { setData(res); setRevealed({}); setLoadedKey(loadKey) } },
      (e: unknown) => { if (active) { showError(e); setLoadedKey(loadKey) } },
    )
    return () => { active = false }
  }, [profileId, loadKey])

  const toggleReveal = (loginId: string) => {
    if (revealed[loginId]) {
      setRevealed(prev => { const next = { ...prev }; delete next[loginId]; return next })
      return
    }
    setRevealingId(loginId)
    api.revealBrowserLogin(profileId, loginId).then(
      entry => setRevealed(prev => ({ ...prev, [loginId]: entry })),
      (e: unknown) => showError(e),
    ).finally(() => setRevealingId(curr => (curr === loginId ? null : curr)))
  }

  const copyField = (loginId: string, field: 'username' | 'password') => {
    api.copyBrowserLogin(profileId, loginId, field).then(
      () => showToast(field === 'password' ? t('Copied (clears in 30s)') : t('Copied')),
      (e: unknown) => showError(e),
    )
  }

  const saveToVault = (loginId: string) => {
    setSavingId(loginId)
    api.saveBrowserLoginToVault(profileId, loginId).then(
      summary => { onSavedToVault(summary); showToast(t('Saved to Vault')) },
      (e: unknown) => showError(e),
    ).finally(() => setSavingId(curr => (curr === loginId ? null : curr)))
  }

  const importAll = () => {
    setImportingAll(true)
    api.importAllBrowserLoginsToVault(profileId).then(
      res => {
        onImportedAll(res.entries)
        showImportOutcomeToast(res)
        if (res.primaryPasswordProtected) load()
      },
      (e: unknown) => showError(e),
    ).finally(() => setImportingAll(false))
  }

  const loading = loadedKey !== loadKey || refreshing
  return {
    data, loading, revealed, revealingId, savingId, importingAll,
    load, toggleReveal, copyField, saveToVault, importAll,
  }
}

export function BrowserLoginsCard({
  profileId,
  machineRunning,
  onSavedToVault,
  onImportedAll,
}: {
  profileId: string
  machineRunning: boolean
  onSavedToVault: (entry: VaultEntrySummary) => void
  onImportedAll: (entries: VaultEntrySummary[]) => void
}) {
  const {
    data, loading, revealed, revealingId, savingId, importingAll,
    load, toggleReveal, copyField, saveToVault, importAll,
  } = useBrowserLogins(profileId, machineRunning, onSavedToVault, onImportedAll)
  const [page, setPage] = useState(1)
  const [starting, setStarting] = useState(false)
  const [prevProfileId, setPrevProfileId] = useState(profileId)
  if (profileId !== prevProfileId) {
    setPrevProfileId(profileId)
    setPage(1)
  }

  const startMachine = () => {
    setStarting(true)
    startMachineWithCheck(profileId).catch(showError).finally(() => setStarting(false))
  }

  const logins = data?.status === 'ready' ? data.logins : []
  const paged = slicePage(logins, page, INLINE_PAGE_SIZE)
  const canImportAll = !loading && !importingAll && data?.status === 'ready' && logins.length > 0

  return (
    <SettingsSection
      title={t("From this profile's browser")}
      icon={<CompassIcon aria-hidden />}
      headerAction={(
        <div className="flex items-center gap-1.5">
          <Button size="xs" variant="outline" disabled={!canImportAll} onClick={importAll}>
            {importingAll ? <Spinner /> : <DownloadIcon aria-hidden />}
            {t('Import all')}
          </Button>
          <Button size="xs" variant="ghost" disabled={loading || importingAll} onClick={load}>
            {loading ? <Spinner /> : <RefreshCwIcon aria-hidden />}
            {t('Refresh')}
          </Button>
        </div>
      )}
    >
      {!data || loading ? (
        <SettingsRowsSkeleton rows={2} icon={false} description control="actions" label={t('Reading saved browser logins…')} />
      ) : data.status === 'machineStopped' ? (
        <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-4 text-xs text-muted-foreground">
          <span>{t("Start this profile's machine to view saved browser logins.")}</span>
          <StartButton size="xs" variant="outline" busy={starting} disabled={starting} onClick={startMachine}>
            {t('Start machine')}
          </StartButton>
        </div>
      ) : data.status === 'primaryPassword' ? (
        <div className="flex items-start gap-2 px-4 py-4 text-xs text-muted-foreground">
          <LockIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          <span>
            {t('This browser has a Primary Password set, so saved logins cannot be read automatically.')}
          </span>
        </div>
      ) : logins.length === 0 ? (
        <p className="px-4 py-4 text-xs text-muted-foreground">
          {t('No saved logins found in the browser.')}
        </p>
      ) : (
        <div className="flex flex-col">
          {paged.items.map(login => (
            <BrowserLoginRow
              key={login.id}
              profileId={profileId}
              login={login}
              revealed={revealed[login.id] ?? null}
              revealing={revealingId === login.id}
              saving={savingId === login.id}
              onToggleReveal={toggleReveal}
              onCopy={copyField}
              onSaveToVault={saveToVault}
            />
          ))}
          <PaginationBar
            page={paged.page}
            totalPages={paged.totalPages}
            from={paged.from}
            to={paged.to}
            total={logins.length}
            label={t('Browser logins pages')}
            onPage={setPage}
          />
        </div>
      )}
    </SettingsSection>
  )
}
