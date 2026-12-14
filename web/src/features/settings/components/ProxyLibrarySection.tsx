/* Settings → Proxies: the shared proxy library. One card of collapsible rows
   split by hairlines (docs/DESIGN.md §13), with live reachability + country +
   RTT checks, inline edit, safe delete (copying inline exits to referencing
   profiles when requested), and bulk import. */
import { useEffect, useState } from 'react'
import {
  EllipsisIcon, GlobeIcon, KeyRoundIcon, ListPlusIcon, NetworkIcon, PencilIcon,
  RefreshCwIcon, ServerIcon, TagIcon, Trash2Icon, UserRoundIcon,
} from 'lucide-react'

import { api, CoreError, type ProxyKind, type ProxyNames, type SavedProxyView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useLoad } from '~/shared/lib/use-load'
import { whyWords } from '~/shared/network-words'
import { countryFlag, countryName } from '~/shared/profile-words'
import { BulkImportDialog } from '~/shared/proxy-bulk-import'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { type DotTone } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { FoldRow } from '~/shared/ui/fold-row'
import { Input } from '~/shared/ui/input'
import { SearchInput } from '~/shared/ui/input-group'
import { Menu, MenuItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsFooter, SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

const KINDS: SelectOption<ProxyKind>[] = [
  { value: 'socks5', label: 'SOCKS5' },
  { value: 'http', label: 'HTTP' },
]

const NAMES: SelectOption<ProxyNames>[] = [
  { value: 'proxy', label: t('By the proxy') },
  { value: 'host', label: t('Through this computer') },
]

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

function ProxyEditForm({ proxy, onSaved }: { proxy: SavedProxyView; onSaved: (next: SavedProxyView) => void }) {
  const [name, setName] = useState(proxy.name ?? '')
  const [kind, setKind] = useState<ProxyKind>(proxy.kind)
  const [endpoint, setEndpoint] = useState(proxy.endpoint)
  const [user, setUser] = useState(proxy.user ?? '')
  const [password, setPassword] = useState('')
  const [names, setNames] = useState<ProxyNames>(proxy.names)
  const [askHost, setAskHost] = useState(false)
  const [busy, setBusy] = useState(false)
  const keepsPassword = proxy.hasPassword && user === (proxy.user ?? '')

  const save = () => {
    setBusy(true)
    api.saveProxy({ id: proxy.id, name, kind, endpoint, user, password: password || undefined, names })
      .then(updated => { setPassword(''); showToast(t('Proxy saved'), 'success'); onSaved(updated) }, showError)
      .finally(() => setBusy(false))
  }

  return (
    <SettingsGroup variant="fold">
      <SettingsRow title={t('Name')} icon={<TagIcon />}
        control={<Input aria-label={t('Name')} value={name} placeholder={t('Optional label')} className="w-64"
          onChange={e => setName(e.currentTarget.value)} />} />
      <SettingsRow title={t('Type')} icon={<GlobeIcon />}
        control={<OptionSelect label={t('Type')} value={kind} options={KINDS} className="w-48" onChange={setKind} />} />
      <SettingsRow title={t('Address')} icon={<ServerIcon />}
        control={<Input font="mono" aria-label={t('Address')} value={endpoint} placeholder="host:port" className="w-64"
          onChange={e => setEndpoint(e.currentTarget.value)} />} />
      <SettingsRow title={t('User')} icon={<UserRoundIcon />}
        control={<Input aria-label={t('User')} value={user} placeholder={t('none')} className="w-64"
          onChange={e => setUser(e.currentTarget.value)} />} />
      <SettingsRow title={t('Password')} icon={<KeyRoundIcon />}
        description={keepsPassword && password === '' ? t('Saved in the secret store') : undefined}
        control={<PasswordInput aria-label={t('Password')} value={password}
          placeholder={keepsPassword ? '••••••••' : t('none')} className="w-64" autoComplete="off"
          showLabel={t('Show the password')} hideLabel={t('Hide the password')}
          onChange={e => setPassword(e.currentTarget.value)} />} />
      {kind === 'socks5' ? (
        <SettingsRow title={t('Site names')} icon={<NetworkIcon />}
          control={<OptionSelect label={t('Site names')} value={names} options={NAMES} className="w-48"
            onChange={v => (v === 'host' ? setAskHost(true) : setNames(v))} />} />
      ) : null}
      <SettingsFooter>
        <Button size="xs" variant="outline" className="ms-auto" disabled={busy || !endpoint.trim()} onClick={save}>
          {busy ? <Spinner /> : null}
          {t('Save')}
        </Button>
      </SettingsFooter>
      <ConfirmDialog open={askHost} destructive title={t('Look the site names up on this computer?')}
        cancel={t('Keep it through the proxy')} action={t('Switch anyway')}
        onClose={() => setAskHost(false)} onConfirm={() => setNames('host')}>
        {t("This computer's DNS and your internet provider will see every site name the machine visits. This can reveal the profile.")}
      </ConfirmDialog>
    </SettingsGroup>
  )
}

function ProxyLibraryRow({ proxy, checking, open, onOpenChange, onCheck, onSaved, onDelete }: {
  proxy: SavedProxyView
  checking: boolean
  open: boolean
  onOpenChange: (open: boolean) => void
  onCheck: () => void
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

export function ProxyLibrarySection() {
  const { state, reload } = useLoad(() => api.listProxies(), 'proxies')
  const [changed, setChanged] = useState<SavedProxyView[] | null>(null)
  const [openId, setOpenId] = useState<string | null>(null)
  const [checkingIds, setCheckingIds] = useState<Set<string>>(() => new Set())
  const [importing, setImporting] = useState(false)
  const [deleting, setDeleting] = useState<SavedProxyView | null>(null)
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
      .then(() => setChanged((list ?? []).filter(p => p.id !== target.id)), (e: unknown) => {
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
      {list.length === 0 ? (
        <SettingsNote>
          {t('No saved proxies yet. Paste a proxy on any profile’s Network tab or import a list here.')}
        </SettingsNote>
      ) : filtered.length === 0 ? (
        <SettingsNote>
          <span className="text-xs text-muted-foreground">{t('No matching saved proxies')}</span>
        </SettingsNote>
      ) : (
        filtered.map(proxy => (
          <ProxyLibraryRow key={proxy.id} proxy={proxy} checking={checkingIds.has(proxy.id)}
            open={openId === proxy.id} onOpenChange={on => setOpenId(on ? proxy.id : null)}
            onCheck={() => checkIds([proxy.id])}
            onSaved={next => setChanged(list.map(p => (p.id === next.id ? next : p)))}
            onDelete={() => setDeleting(proxy)} />
        ))
      )}
      <BulkImportDialog open={importing} onOpenChange={setImporting}
        onImported={added => { if (added.length > 0) setChanged([...list, ...added]) }} />
      <ProxyDeleteDialog deleting={deleting} onClose={() => setDeleting(null)} onConfirm={confirmDelete} />
    </SettingsSection>
  )
}
