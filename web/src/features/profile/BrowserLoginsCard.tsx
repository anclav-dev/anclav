/* Read-only «From this profile's browser» card inside `VaultSection.tsx`.
   Reads Camoufox saved logins on demand; passwords stay masked until explicitly
   revealed, copy with 30s auto-clear, or save to the profile's encrypted Vault. */
import { useCallback, useEffect, useRef, useState } from 'react'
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
import { FailureNote } from '~/shared/ui/failure-note'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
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

type LoginsSettled =
  | { key: string; data: BrowserLoginsView }
  | { key: string; error: unknown }

type RequestGuard = {
  isCurrent: (targetId: string, gen: number) => boolean
  isProfileActive: (targetId: string) => boolean
  currentGen: () => number
}

function useBrowserLoginsList(profileId: string, loadKey: string, onReset: () => void) {
  const [settled, setSettled] = useState<LoginsSettled | null>(null)
  const [refreshing, setRefreshing] = useState(false)
  const profileIdRef = useRef(profileId)
  const genRef = useRef(0)
  const mountedRef = useRef(true)

  const [shownKey, setShownKey] = useState(loadKey)
  if (loadKey !== shownKey) {
    setShownKey(loadKey)
    setRefreshing(false)
    onReset()
  }

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const isCurrent = useCallback(
    (targetId: string, gen: number) => mountedRef.current && profileIdRef.current === targetId && genRef.current === gen,
    [],
  )
  const isProfileActive = useCallback(
    (targetId: string) => mountedRef.current && profileIdRef.current === targetId,
    [],
  )

  const load = useCallback(() => {
    const targetId = profileId
    const targetKey = loadKey
    const gen = ++genRef.current
    setRefreshing(true)
    onReset()
    api.listBrowserLogins(targetId).then(
      res => { if (isCurrent(targetId, gen)) setSettled({ key: targetKey, data: res }) },
      (e: unknown) => {
        if (!isCurrent(targetId, gen)) return
        setSettled({ key: targetKey, error: e })
        showError(e)
      },
    ).finally(() => { if (isCurrent(targetId, gen)) setRefreshing(false) })
  }, [profileId, loadKey, isCurrent, onReset])

  useEffect(() => {
    profileIdRef.current = profileId
    const targetId = profileId
    const gen = ++genRef.current
    let active = true
    api.listBrowserLogins(targetId).then(
      res => { if (active && isCurrent(targetId, gen)) { setSettled({ key: loadKey, data: res }); onReset() } },
      (e: unknown) => { if (active && isCurrent(targetId, gen)) { setSettled({ key: loadKey, error: e }); showError(e) } },
    )
    return () => { active = false; genRef.current += 1 }
  }, [profileId, loadKey, isCurrent, onReset])

  const current = settled?.key === loadKey ? settled : null
  const guard: RequestGuard = { isCurrent, isProfileActive, currentGen: () => genRef.current }
  return {
    data: current && 'data' in current ? current.data : null,
    loadError: current && 'error' in current ? current.error : null,
    loading: current === null || refreshing,
    load,
    guard,
  }
}

function useBrowserLogins(
  profileId: string,
  machineRunning: boolean,
  onSavedToVault: (entry: VaultEntrySummary) => void,
  onImportedAll: (entries: VaultEntrySummary[]) => void,
) {
  const loadKey = `${profileId}:${machineRunning ? 'run' : 'stop'}`
  const [revealed, setRevealed] = useState<Record<string, BrowserLoginRevealed>>({})
  const [revealingId, setRevealingId] = useState<string | null>(null)
  const [savingId, setSavingId] = useState<string | null>(null)
  const [importingAll, setImportingAll] = useState(false)

  const resetActions = useCallback(() => {
    setRevealed({})
    setRevealingId(null)
    setSavingId(null)
    setImportingAll(false)
  }, [])

  const { data, loadError, loading, load, guard } = useBrowserLoginsList(profileId, loadKey, resetActions)

  const toggleReveal = (loginId: string) => {
    if (revealed[loginId]) {
      setRevealed(prev => { const next = { ...prev }; delete next[loginId]; return next })
      return
    }
    const targetId = profileId
    const gen = guard.currentGen()
    setRevealingId(loginId)
    api.revealBrowserLogin(targetId, loginId).then(
      entry => { if (guard.isCurrent(targetId, gen)) setRevealed(prev => ({ ...prev, [loginId]: entry })) },
      (e: unknown) => { if (guard.isCurrent(targetId, gen)) showError(e) },
    ).finally(() => { if (guard.isProfileActive(targetId)) setRevealingId(curr => (curr === loginId ? null : curr)) })
  }

  const copyField = (loginId: string, field: 'username' | 'password') => {
    const targetId = profileId
    const gen = guard.currentGen()
    api.copyBrowserLogin(targetId, loginId, field).then(
      () => { if (guard.isCurrent(targetId, gen)) showToast(field === 'password' ? t('Copied (clears in 30s)') : t('Copied')) },
      (e: unknown) => { if (guard.isCurrent(targetId, gen)) showError(e) },
    )
  }

  const saveToVault = (loginId: string) => {
    const targetId = profileId
    const gen = guard.currentGen()
    setSavingId(loginId)
    api.saveBrowserLoginToVault(targetId, loginId).then(
      summary => { if (guard.isCurrent(targetId, gen)) { onSavedToVault(summary); showToast(t('Saved to Vault')) } },
      (e: unknown) => { if (guard.isCurrent(targetId, gen)) showError(e) },
    ).finally(() => { if (guard.isProfileActive(targetId)) setSavingId(curr => (curr === loginId ? null : curr)) })
  }

  const importAll = () => {
    const targetId = profileId
    const gen = guard.currentGen()
    setImportingAll(true)
    api.importAllBrowserLoginsToVault(targetId).then(
      res => {
        if (!guard.isCurrent(targetId, gen)) return
        onImportedAll(res.entries)
        showImportOutcomeToast(res)
        if (res.primaryPasswordProtected) load()
      },
      (e: unknown) => { if (guard.isCurrent(targetId, gen)) showError(e) },
    ).finally(() => { if (guard.isCurrent(targetId, gen)) setImportingAll(false) })
  }

  return {
    data, loadError, loading, revealed, revealingId, savingId, importingAll,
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
    data, loadError, loading, revealed, revealingId, savingId, importingAll,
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
      {loading ? (
        <SettingsRowsSkeleton rows={2} icon={false} description control="actions" label={t('Reading saved browser logins…')} />
      ) : loadError !== null ? (
        <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-4">
          <FailureNote error={loadError} />
          <Button size="xs" variant="outline" onClick={load}>{t('Retry')}</Button>
        </div>
      ) : !data ? null : data.status === 'machineStopped' ? (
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
          <PaginatedBody
            className="flex flex-col"
            active={paged.totalPages > 1}
            isFullPage={paged.items.length === INLINE_PAGE_SIZE}
            page={paged.page}
            resetKey={profileId}
          >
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
          </PaginatedBody>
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
