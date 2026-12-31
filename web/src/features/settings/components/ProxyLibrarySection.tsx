/* Settings → Proxies: the shared proxy library. One card of collapsible rows
   split by hairlines (docs/DESIGN.md §13), with live reachability + country +
   RTT checks, inline add with protocol auto-detect, inline edit, safe delete
   (copying inline exits to referencing profiles when requested), and bulk import. */
import { useEffect, useState } from 'react'
import {
  DownloadIcon, EllipsisIcon, GlobeIcon, NetworkIcon, PencilIcon, RadarIcon, RefreshCwIcon, Trash2Icon,
} from 'lucide-react'

import { api, CoreError, type ProxyProtocolChoice, type SavedProxyView } from '~/shared/api'
import { hasFlag } from '~/shared/flag-svgs'
import { t, tn } from '~/shared/i18n'
import { clampPage, pageCount, slicePage } from '~/shared/lib/pagination'
import { useLoad } from '~/shared/lib/use-load'
import { whyWords } from '~/shared/network-words'
import { countryName } from '~/shared/profile-words'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { type DotTone } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { Flag } from '~/shared/ui/flag'
import { FoldRow } from '~/shared/ui/fold-row'
import { Hint } from '~/shared/ui/hint'
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsNote, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsGroupSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { ProxyEditForm } from './ProxyEditForm'
import {
  ProxyLibraryAddRow, ProxyLibraryDialogs, ProxyLibraryFilterBar, ProxyLibraryHeaderActions,
  ProxyLibraryLocalRow, type ProxyStatusFilter,
} from './ProxyLibraryParts'

function proxyTone(p: SavedProxyView): DotTone {
  if (!p.lastCheck) return 'off'
  return p.lastCheck.ok ? 'ok' : 'broken'
}

function proxyToneHint(p: SavedProxyView): string {
  if (!p.lastCheck) return t('Not checked yet')
  return p.lastCheck.ok ? t('Worked at the last check') : t('Failed at the last check')
}

function proxySummary(p: SavedProxyView): string {
  const parts: string[] = [p.kind === 'socks5' ? 'SOCKS5' : 'HTTP']
  if (p.name) parts.push(p.endpoint)
  if (p.lastCheck) {
    if (p.lastCheck.ok) {
      if (p.lastCheck.ip) parts.push(p.lastCheck.ip)
      parts.push(t('Check took {n} ms', { n: p.lastCheck.rttMs }))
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

const FILTER_THRESHOLD = 5
const PROXY_PAGE_SIZE = 5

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

function ProxyLibraryRow({ proxy, checking, open, flushTop, flushBottom, onOpenChange, onCheck, onQuality, onExport, onSaved, onDelete }: {
  proxy: SavedProxyView
  checking: boolean
  open: boolean
  flushTop: boolean
  flushBottom: boolean
  onOpenChange: (open: boolean) => void
  onCheck: () => void
  onQuality: () => void
  onExport: () => void
  onSaved: (next: SavedProxyView) => void
  onDelete: () => void
}) {
  return (
    <FoldRow open={open} onOpenChange={onOpenChange} flushTop={flushTop} flushBottom={flushBottom}
      icon={hasFlag(proxy.lastCheck?.country) ? <Flag code={proxy.lastCheck?.country} /> : <GlobeIcon className="size-4" aria-hidden />}
      tone={proxyTone(proxy)}
      toneHint={proxyToneHint(proxy)}
      title={<VisibleText text={proxy.name ?? proxy.endpoint} />}
      label={proxy.name ?? proxy.endpoint}
      summary={(
        <Hint align="start" text={t('Type, the address sites see, response time and profiles using it')}>
          <span className="tabular-nums"><VisibleText text={proxySummary(proxy)} /></span>
        </Hint>
      )}
      actions={
        <>
          <Hint wrap text={t('Test it now: does it answer, its address, country and speed')}>
            <Button size="xs" variant="outline" disabled={checking} onClick={onCheck}>
              {checking ? <Spinner /> : <RefreshCwIcon />}
              {t('Check')}
            </Button>
          </Hint>
          <Menu>
            <MenuTrigger render={<IconButton label={t('Proxy actions')} hint={t('Edit, check, export or delete this proxy')}><EllipsisIcon aria-hidden /></IconButton>} />
            <MenuPopup align="end">
              <MenuItem onClick={() => onOpenChange(!open)}><PencilIcon />{t('Edit')}</MenuItem>
              <MenuItem onClick={onCheck} hint={t('Test it now: does it answer, its address, country and speed')}><RefreshCwIcon />{t('Check')}</MenuItem>
              <MenuItem onClick={onQuality} hint={t('Ask reputation services whether sites may flag its address')}><RadarIcon />{t('Check IP quality')}</MenuItem>
              <MenuItem onClick={onExport} hint={t('Copy it in a format other apps understand')}><DownloadIcon />{t('Export…')}</MenuItem>
              <MenuSeparator />
              <MenuItem variant="destructive" onClick={onDelete} hint={t('Remove it from the list; profiles using it keep their copy')}><Trash2Icon />{t('Delete')}</MenuItem>
            </MenuPopup>
          </Menu>
        </>
      }>
      <ProxyEditForm proxy={proxy} onSaved={onSaved} />
    </FoldRow>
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

function ProxyLibraryBody({
  list, filtered, sliced, resetKey, flushTop, checkingIds, openId, onOpenId, onPage, onCheck, onQuality, onExport, onSaved, onDelete,
}: {
  list: SavedProxyView[]
  filtered: SavedProxyView[]
  sliced: ReturnType<typeof slicePage<SavedProxyView>>
  resetKey: string
  flushTop: boolean
  checkingIds: Set<string>
  openId: string | null
  onOpenId: (id: string | null) => void
  onPage: (page: number) => void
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
  const hasFooter = sliced.totalPages > 1
  return (
    <>
      <PaginatedBody
        divided
        active={hasFooter}
        isFullPage={sliced.items.length === PROXY_PAGE_SIZE}
        suspendLock={openId !== null}
        page={sliced.page}
        resetKey={resetKey}
      >
        {sliced.items.map(proxy => (
          <ProxyLibraryRow key={proxy.id} proxy={proxy} checking={checkingIds.has(proxy.id)}
            open={openId === proxy.id} flushTop={flushTop} flushBottom={hasFooter}
            onOpenChange={on => onOpenId(on ? proxy.id : null)}
            onCheck={() => onCheck(proxy.id)} onQuality={() => onQuality(proxy)}
            onExport={() => onExport(proxy)} onSaved={onSaved} onDelete={() => onDelete(proxy)} />
        ))}
      </PaginatedBody>
      <PaginationBar
        page={sliced.page}
        totalPages={sliced.totalPages}
        from={sliced.from}
        to={sliced.to}
        total={filtered.length}
        label={t('Proxy pages')}
        onPage={onPage}
      />
    </>
  )
}

function useProxyLibraryState() {
  const { state, reload } = useLoad(() => api.listProxies(), 'proxies')
  const [changed, setChanged] = useState<SavedProxyView[] | null>(null)
  const [checkingIds, setCheckingIds] = useState<Set<string>>(() => new Set())
  const [deleting, setDeleting] = useState<SavedProxyView | null>(null)
  const [removingFailed, setRemovingFailed] = useState(false)
  const list = changed ?? (state.status === 'ready' ? state.value : null)

  useEffect(() => api.onProxyCheck(ev => {
    // Only the final response has been compared with the current credentials.
    setCheckingIds(prev => {
      if (!prev.has(ev.id)) return prev
      const next = new Set(prev)
      next.delete(ev.id)
      return next
    })
  }), [])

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

  return {
    state, reload, list, setChanged, checkingIds, deleting, setDeleting,
    removingFailed, checkIds, confirmDelete, removeFailed,
  }
}

export function ProxyLibrarySection() {
  const {
    state, reload, list, setChanged, checkingIds, deleting, setDeleting,
    removingFailed, checkIds, confirmDelete, removeFailed,
  } = useProxyLibraryState()
  const [openId, setOpenId] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [addLine, setAddLine] = useState('')
  const [addProtocol, setAddProtocol] = useState<ProxyProtocolChoice>('auto')
  const [addError, setAddError] = useState('')
  const [importing, setImporting] = useState(false)
  const [qualityProxy, setQualityProxy] = useState<SavedProxyView | null>(null)
  const [exportProxy, setExportProxy] = useState<SavedProxyView | null>(null)
  const [query, setQuery] = useState('')
  const [statusFilter, setStatusFilter] = useState<ProxyStatusFilter>('all')
  const [page, setPage] = useState(1)

  if (!list) {
    return state.status === 'error' ? (
      <div className="flex flex-col items-start gap-2 text-sm">
        <span className="text-foreground">{t("Couldn't load the proxies")}</span>
        <span className="text-xs text-muted-foreground">{state.message}</span>
        <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
      </div>
    ) : <SettingsGroupSkeleton rows={3} title headerAction description control="actions" label={t('Loading')} />
  }

  const failedProxies = list.filter(p => p.lastCheck && !p.lastCheck.ok)
  const showFilter = list.length > FILTER_THRESHOLD
  const needle = showFilter ? query.trim().toLowerCase() : ''
  const filtered = showFilter ? list.filter(p => matchesLibraryFilter(p, needle, statusFilter)) : list
  const sliced = slicePage(filtered, page, PROXY_PAGE_SIZE)
  if (filtered.length > 0 && page !== sliced.page) {
    setPage(sliced.page)
  }

  const onAddedProxy = (saved: SavedProxyView) => {
    setAdding(false); setAddLine(''); setAddProtocol('auto'); setAddError('')
    const exists = list.some(p => p.id === saved.id)
    setChanged(prev => {
      const base = prev ?? list
      return base.some(p => p.id === saved.id) ? base : [...base, saved]
    })
    if (!exists && !needle && statusFilter === 'all') setPage(pageCount(list.length + 1, PROXY_PAGE_SIZE))
  }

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
          onAdd={() => { setAdding(v => { if (v) { setAddLine(''); setAddProtocol('auto') } return !v }); setAddError('') }}
          onImport={() => setImporting(true)}
        />
      )}>
      <ProxyLibraryLocalRow
        proxies={list}
        onSaved={onAddedProxy}
        onRequireAuth={item => {
          setAdding(true)
          setAddLine(`${item.kind}://${item.endpoint}`)
          setAddProtocol(item.kind)
          setAddError(t('This local proxy requires authentication. Add user:pass@ before the address.'))
        }}
      />
      {adding ? (
        <ProxyLibraryAddRow
          line={addLine} onLine={next => { setAddLine(next); setAddError('') }}
          protocol={addProtocol} onProtocol={setAddProtocol} error={addError || undefined}
          onClose={() => { setAdding(false); setAddLine(''); setAddProtocol('auto'); setAddError('') }}
          onSaved={onAddedProxy}
        />
      ) : null}
      {showFilter ? (
        <ProxyLibraryFilterBar query={query} statusFilter={statusFilter}
          onQuery={next => { setQuery(next); setPage(1) }}
          onStatus={next => { setStatusFilter(next); setPage(1) }} />
      ) : null}
      <ProxyLibraryBody
        list={list} filtered={filtered} sliced={sliced} resetKey={`${needle}:${statusFilter}`}
        flushTop checkingIds={checkingIds} openId={openId} onOpenId={setOpenId}
        onPage={next => { setOpenId(null); setPage(clampPage(next, sliced.totalPages)) }}
        onCheck={id => checkIds([id])} onQuality={setQualityProxy} onExport={setExportProxy}
        onSaved={next => setChanged(prev => (prev ?? list).map(p => (p.id === next.id ? next : p)))} onDelete={setDeleting}
      />
      <ProxyLibraryDialogs
        importing={importing} onImportingChange={setImporting}
        onImported={saved => setChanged(prev => {
          const merged = new Map((prev ?? list).map(p => [p.id, p]))
          for (const proxy of saved) merged.set(proxy.id, proxy)
          return [...merged.values()]
        })}
        deleting={deleting} onCloseDelete={() => setDeleting(null)} onConfirmDelete={confirmDelete}
        qualityProxy={qualityProxy} onCloseQuality={() => setQualityProxy(null)}
        exportProxy={exportProxy} onCloseExport={() => setExportProxy(null)}
      />
    </SettingsSection>
  )
}
