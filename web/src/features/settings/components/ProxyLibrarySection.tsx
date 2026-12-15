/* Settings → Proxies: the shared proxy library. One card of collapsible rows
   split by hairlines (docs/DESIGN.md §13), with live reachability + country +
   RTT checks, inline edit, safe delete (copying inline exits to referencing
   profiles when requested), and bulk import. */
import { useEffect, useState } from 'react'
import {
  DownloadIcon, EllipsisIcon, GlobeIcon, ListPlusIcon, NetworkIcon, PencilIcon,
  RadarIcon, RefreshCwIcon, Trash2Icon,
} from 'lucide-react'

import { api, CoreError, type SavedProxyView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { IpQualityModal } from '~/shared/ip-quality/IpQualityModal'
import { useLoad } from '~/shared/lib/use-load'
import { whyWords } from '~/shared/network-words'
import { countryFlag, countryName } from '~/shared/profile-words'
import { BulkImportDialog } from '~/shared/proxy-bulk-import'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { type DotTone } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { FoldRow } from '~/shared/ui/fold-row'
import { SearchInput } from '~/shared/ui/input-group'
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsNote, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { ProxyEditForm } from './ProxyEditForm'
import { ProxyExportDialog } from './ProxyExportDialog'

function proxyTone(p: SavedProxyView): DotTone {
  if (!p.lastCheck) return 'off'
  return p.lastCheck.ok ? 'ok' : 'broken'
}

function proxySummary(p: SavedProxyView): string {
  const parts: string[] = [p.kind === 'socks5' ? 'SOCKS5' : 'HTTP']
  if (p.name) parts.push(p.endpoint)
  if (p.lastCheck) {
    if (p.lastCheck.ok) {
      if (p.lastCheck.ip) parts.push(p.lastCheck.ip)
      parts.push(`${p.lastCheck.rttMs} ms`)
    } else {
      parts.push((p.lastCheck.why ? whyWords(p.lastCheck.why) : '') || t('Unreachable'))
    }
  } else {
    parts.push(t('Not checked'))
  }
  if (p.profileCount > 0) {
    parts.push(tn(p.profileCount, { one: '{n} profile', other: '{n} profiles' }))
  }
  return parts.join(' · ')
}

type ProxyStatusFilter = 'all' | 'working' | 'failed' | 'unchecked'

const FILTER_THRESHOLD = 5

function statusFilterOptions(): SelectOption<ProxyStatusFilter>[] {
  return [
    { value: 'all', label: t('All') },
    { value: 'working', label: t('Working') },
    { value: 'failed', label: t('Failed') },
    { value: 'unchecked', label: t('Unchecked') },
  ]
}

function matchesLibraryFilter(p: SavedProxyView, needle: string, status: ProxyStatusFilter): boolean {
  if (status === 'working' && !p.lastCheck?.ok) return false
  if (status === 'failed' && (!p.lastCheck || p.lastCheck.ok)) return false
  if (status === 'unchecked' && p.lastCheck) return false
  if (!needle) return true
  const code = p.lastCheck?.country
  const countryLabel = code ? countryName(code).toLowerCase() : ''
  return p.endpoint.toLowerCase().includes(needle)
    || (p.name?.toLowerCase().includes(needle) ?? false)
    || (code?.toLowerCase().includes(needle) ?? false)
    || countryLabel.includes(needle)
    || (p.lastCheck?.ip?.toLowerCase().includes(needle) ?? false)
    || p.kind.toLowerCase().includes(needle)
}

function ProxyLibraryRow({ proxy, checking, open, onOpenChange, onCheck, onQuality, onExport, onSaved, onDelete }: {
  proxy: SavedProxyView
  checking: boolean
  open: boolean
  onOpenChange: (open: boolean) => void
  onCheck: () => void
  onQuality: () => void
  onExport: () => void
  onSaved: (next: SavedProxyView) => void
  onDelete: () => void
}) {
  const flag = countryFlag(proxy.lastCheck?.country)
  return (
    <FoldRow open={open} onOpenChange={onOpenChange}
      icon={flag ? <span className="text-sm leading-none">{flag}</span> : <GlobeIcon className="size-4" aria-hidden />}
      tone={proxyTone(proxy)}
      title={<VisibleText text={proxy.name ?? proxy.endpoint} />}
      label={proxy.name ?? proxy.endpoint}
      summary={<span className="tabular-nums"><VisibleText text={proxySummary(proxy)} /></span>}
      actions={
        <>
          <Button size="xs" variant="outline" disabled={checking} onClick={onCheck}>
            {checking ? <Spinner /> : <RefreshCwIcon />}
            {t('Check')}
          </Button>
          <Menu>
            <MenuTrigger render={<IconButton label={t('Proxy actions')}><EllipsisIcon aria-hidden /></IconButton>} />
            <MenuPopup align="end">
              <MenuItem onClick={() => onOpenChange(!open)}><PencilIcon />{t('Edit')}</MenuItem>
              <MenuItem onClick={onCheck}><RefreshCwIcon />{t('Check')}</MenuItem>
              <MenuItem onClick={onQuality}><RadarIcon />{t('Check IP quality')}</MenuItem>
              <MenuItem onClick={onExport}><DownloadIcon />{t('Export…')}</MenuItem>
              <MenuSeparator />
              <MenuItem variant="destructive" onClick={onDelete}><Trash2Icon />{t('Delete')}</MenuItem>
            </MenuPopup>
          </Menu>
        </>
      }>
      <ProxyEditForm proxy={proxy} onSaved={onSaved} />
    </FoldRow>
  )
}

function ProxyLibraryFilterBar({ query, statusFilter, onQuery, onStatus }: {
  query: string
  statusFilter: ProxyStatusFilter
  onQuery: (next: string) => void
  onStatus: (next: ProxyStatusFilter) => void
}) {
  return (
    <div className="flex flex-wrap items-center gap-2 px-3 py-2.5 sm:px-4">
      <SearchInput size="compact" className="min-w-44 flex-1" value={query}
        aria-label={t('Filter proxies')} placeholder={t('Filter proxies')}
        onChange={e => onQuery(e.currentTarget.value)} />
      <OptionSelect label={t('Status')} className="w-36" value={statusFilter}
        options={statusFilterOptions()} onChange={onStatus} />
    </div>
  )
}

async function deleteFailedProxies(targets: readonly SavedProxyView[]): Promise<{
  deletedIds: Set<string>
  firstErr: unknown
}> {
  const results = await Promise.allSettled(targets.map(p => api.deleteProxy(p.id, p.profileCount > 0)))
  const deletedIds = new Set<string>()
  let firstErr: unknown = null
  results.forEach((res, idx) => {
    const target = targets[idx]
    if (res.status === 'fulfilled' && target) deletedIds.add(target.id)
    else if (res.status === 'rejected' && firstErr === null) firstErr = res.reason
  })
  return { deletedIds, firstErr }
}

function ProxyLibraryHeaderActions({
  totalCount,
  failedCount,
  checking,
  removingFailed,
  onRemoveFailed,
  onCheckAll,
  onImport,
}: {
  totalCount: number
  failedCount: number
  checking: boolean
  removingFailed: boolean
  onRemoveFailed: () => void
  onCheckAll: () => void
  onImport: () => void
}) {
  return (
    <div className="flex items-center gap-2">
      {failedCount > 0 ? (
        <Button size="xs" variant="destructive-outline" disabled={removingFailed || checking} onClick={onRemoveFailed}>
          {removingFailed ? <Spinner /> : <Trash2Icon aria-hidden />}
          {t('Remove failed ({n})', { n: failedCount })}
        </Button>
      ) : null}
      {totalCount > 0 ? (
        <Button size="xs" variant="outline" disabled={checking || removingFailed} onClick={onCheckAll}>
          {checking ? <Spinner /> : <RefreshCwIcon />}
          {t('Check all')}
        </Button>
      ) : null}
      <Button size="xs" variant="outline" onClick={onImport}>
        <ListPlusIcon />
        {t('Import list…')}
      </Button>
    </div>
  )
}

function ProxyDeleteDialog({ deleting, onClose, onConfirm }: {
  deleting: SavedProxyView | null
  onClose: () => void
  onConfirm: () => void
}) {
  return (
    <ConfirmDialog open={deleting !== null} destructive
      title={deleting ? <VisibleText text={t('Delete proxy «{name}»?', { name: deleting.name ?? deleting.endpoint })} /> : ''}
      action={deleting && deleting.profileCount > 0 ? t('Copy to profiles & delete') : t('Delete')}
      onClose={onClose} onConfirm={onConfirm}>
      {deleting && deleting.profileCount > 0
        ? <VisibleText text={t('Used by {profiles}. Its settings and password will be copied into each profile before deleting it from the library.', { profiles: deleting.profiles.join(', ') })} />
        : t('This proxy and its password will be removed from the library.')}
    </ConfirmDialog>
  )
}

function ProxyLibraryDialogs({
  importing, onImportingChange, onImported, deleting, onCloseDelete, onConfirmDelete,
  qualityProxy, onCloseQuality, exportProxy, onCloseExport,
}: {
  importing: boolean
  onImportingChange: (open: boolean) => void
  onImported: (added: SavedProxyView[]) => void
  deleting: SavedProxyView | null
  onCloseDelete: () => void
  onConfirmDelete: () => void
  qualityProxy: SavedProxyView | null
  onCloseQuality: () => void
  exportProxy: SavedProxyView | null
  onCloseExport: () => void
}) {
  return (
    <>
      <BulkImportDialog open={importing} onOpenChange={onImportingChange} onImported={onImported} />
      <ProxyDeleteDialog deleting={deleting} onClose={onCloseDelete} onConfirm={onConfirmDelete} />
      <ProxyExportDialog proxy={exportProxy} onClose={onCloseExport} />
      {qualityProxy ? (
        <IpQualityModal open target={{ kind: 'savedProxy', proxyId: qualityProxy.id, label: qualityProxy.name ?? qualityProxy.endpoint }} onClose={onCloseQuality} />
      ) : null}
    </>
  )
}

function ProxyLibraryBody({
  list, filtered, checkingIds, openId, onOpenId, onCheck, onQuality, onExport, onSaved, onDelete,
}: {
  list: SavedProxyView[]
  filtered: SavedProxyView[]
  checkingIds: Set<string>
  openId: string | null
  onOpenId: (id: string | null) => void
  onCheck: (id: string) => void
  onQuality: (proxy: SavedProxyView) => void
  onExport: (proxy: SavedProxyView) => void
  onSaved: (next: SavedProxyView) => void
  onDelete: (proxy: SavedProxyView) => void
}) {
  if (list.length === 0) {
    return <SettingsNote>{t('No saved proxies yet. Paste a proxy on any profile’s Network tab or import a list here.')}</SettingsNote>
  }
  if (filtered.length === 0) {
    return <SettingsNote><span className="text-xs text-muted-foreground">{t('No matching saved proxies')}</span></SettingsNote>
  }
  return filtered.map(proxy => (
    <ProxyLibraryRow key={proxy.id} proxy={proxy} checking={checkingIds.has(proxy.id)}
      open={openId === proxy.id} onOpenChange={on => onOpenId(on ? proxy.id : null)}
      onCheck={() => onCheck(proxy.id)} onQuality={() => onQuality(proxy)}
      onExport={() => onExport(proxy)} onSaved={onSaved} onDelete={() => onDelete(proxy)} />
  ))
}

export function ProxyLibrarySection() {
  const { state, reload } = useLoad(() => api.listProxies(), 'proxies')
  const [changed, setChanged] = useState<SavedProxyView[] | null>(null)
  const [openId, setOpenId] = useState<string | null>(null)
  const [checkingIds, setCheckingIds] = useState<Set<string>>(() => new Set())
  const [importing, setImporting] = useState(false)
  const [deleting, setDeleting] = useState<SavedProxyView | null>(null)
  const [qualityProxy, setQualityProxy] = useState<SavedProxyView | null>(null)
  const [exportProxy, setExportProxy] = useState<SavedProxyView | null>(null)
  const [removingFailed, setRemovingFailed] = useState(false)
  const [query, setQuery] = useState('')
  const [statusFilter, setStatusFilter] = useState<ProxyStatusFilter>('all')
  const list = changed ?? (state.status === 'ready' ? state.value : null)

  useEffect(() => api.onProxyCheck(ev => {
    setChanged(prev => {
      const base = prev ?? (state.status === 'ready' ? state.value : null)
      return base ? base.map(p => (p.id === ev.id ? { ...p, lastCheck: ev.check } : p)) : prev
    })
    setCheckingIds(prev => {
      if (!prev.has(ev.id)) return prev
      const next = new Set(prev)
      next.delete(ev.id)
      return next
    })
  }), [state])

  const checkIds = (ids: string[]) => {
    if (ids.length === 0) return
    setCheckingIds(prev => new Set([...prev, ...ids]))
    api.checkProxies(ids).then(updated => {
      const byId = new Map(updated.map(p => [p.id, p]))
      setChanged(prev => (prev ?? list ?? []).map(p => byId.get(p.id) ?? p))
    }, showError).finally(() => {
      setCheckingIds(prev => { const next = new Set(prev); for (const id of ids) next.delete(id); return next })
    })
  }

  const confirmDelete = () => {
    if (!deleting) return
    const target = deleting
    setDeleting(null)
    api.deleteProxy(target.id, target.profileCount > 0)
      .then(() => setChanged(prev => (prev ?? list ?? []).filter(p => p.id !== target.id)), (e: unknown) => {
        showError(e)
        if (e instanceof CoreError && e.code === 'proxyInUse') api.listProxies().then(setChanged, () => {})
      })
  }

  const removeFailed = async (targets: readonly SavedProxyView[]) => {
    if (removingFailed || targets.length === 0) return
    setRemovingFailed(true)
    try {
      const { deletedIds, firstErr } = await deleteFailedProxies(targets)
      if (deletedIds.size > 0) {
        setChanged(prev => (prev ?? list ?? []).filter(p => !deletedIds.has(p.id)))
        showToast(tn(deletedIds.size, { one: 'Removed {n} failed proxy', other: 'Removed {n} failed proxies' }), 'success')
      }
      if (firstErr !== null) showError(firstErr)
    } finally {
      setRemovingFailed(false)
    }
  }

  if (!list) {
    return state.status === 'error' ? (
      <div className="flex flex-col items-start gap-2 text-sm">
        <span className="text-foreground">{t("Couldn't load the proxies")}</span>
        <span className="text-xs text-muted-foreground">{state.message}</span>
        <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
      </div>
    ) : <RowsSkeleton rows={3} />
  }

  const failedProxies = list.filter(p => p.lastCheck && !p.lastCheck.ok)
  const showFilter = list.length > FILTER_THRESHOLD
  const needle = showFilter ? query.trim().toLowerCase() : ''
  const filtered = showFilter ? list.filter(p => matchesLibraryFilter(p, needle, statusFilter)) : list

  return (
    <SettingsSection title={t('Proxies')} icon={<NetworkIcon aria-hidden />}
      headerAction={(
        <ProxyLibraryHeaderActions
          totalCount={list.length}
          failedCount={failedProxies.length}
          checking={checkingIds.size > 0}
          removingFailed={removingFailed}
          onRemoveFailed={() => { void removeFailed(failedProxies) }}
          onCheckAll={() => checkIds(list.map(p => p.id))}
          onImport={() => setImporting(true)}
        />
      )}>
      {showFilter ? (
        <ProxyLibraryFilterBar query={query} statusFilter={statusFilter}
          onQuery={setQuery} onStatus={setStatusFilter} />
      ) : null}
      <ProxyLibraryBody
        list={list} filtered={filtered} checkingIds={checkingIds} openId={openId} onOpenId={setOpenId}
        onCheck={id => checkIds([id])} onQuality={setQualityProxy} onExport={setExportProxy}
        onSaved={next => setChanged(prev => (prev ?? list).map(p => (p.id === next.id ? next : p)))} onDelete={setDeleting}
      />
      <ProxyLibraryDialogs
        importing={importing} onImportingChange={setImporting}
        onImported={added => { if (added.length > 0) setChanged(prev => [...(prev ?? list), ...added]) }}
        deleting={deleting} onCloseDelete={() => setDeleting(null)} onConfirmDelete={confirmDelete}
        qualityProxy={qualityProxy} onCloseQuality={() => setQualityProxy(null)}
        exportProxy={exportProxy} onCloseExport={() => setExportProxy(null)}
      />
    </SettingsSection>
  )
}
