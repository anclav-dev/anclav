/* Per-profile encrypted Vault section (`ModulesSection.tsx`):
   - Manual entries stored encrypted inside this profile's secret store item
     (never sent to the VM, never shared across profiles).
   - List returns redacted metadata only; secrets reveal on demand one entry at
     a time, and secret copies auto-clear the clipboard after 30 seconds.
   - Live RFC 6238 TOTP code badge with ticking progress bar & 1-click Copy.
   - Read-only «From this profile's browser» saved logins card below when
     Camoufox is installed. */
import { useEffect, useRef, useState } from 'react'
import { KeyRoundIcon, PlusIcon, SearchIcon, ShieldCheckIcon } from 'lucide-react'

import {
  api, type ProfileDetail, type StoreKind, type VaultCopyField, type VaultEntryRevealed, type VaultEntrySummary,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { INLINE_PAGE_SIZE, clampPage, pageCount, slicePage } from '~/shared/lib/pagination'
import { storeName } from '~/shared/secret-store-words'
import { Button, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { InputGroup, InputGroupAddon, InputGroupInput } from '~/shared/ui/input-group'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsFooter, SettingsNote, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { StoreIcon } from '~/shared/ui/store-icons'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserLoginsCard } from './BrowserLoginsCard'
import { notifyVaultChanged } from './vault-events'
import { VaultEntryDialog } from './VaultEntryDialog'
import { VaultEntryRow } from './VaultEntryRow'

function VaultStorageFooter({ onOpenSecretsSettings }: { onOpenSecretsSettings?: () => void }) {
  const [storeKind, setStoreKind] = useState<StoreKind | null>(null)
  useEffect(() => {
    let active = true
    api.secretStore().then(v => { if (active) setStoreKind(v.chosen.kind) }, () => {})
    return () => { active = false }
  }, [])
  return (
    <SettingsFooter>
      <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
        {storeKind ? (
          <span className="inline-flex items-center gap-1.5 text-foreground">
            <StoreIcon kind={storeKind} className="size-3.5" />
            <span>{t('Stored in Secret Store ({store})', { store: storeName(storeKind) })}</span>
          </span>
        ) : (
          <ShieldCheckIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
        )}
        <span>{t('Encrypted on this computer only. Never copied into the VM or shared with other profiles.')}</span>
      </div>
      {onOpenSecretsSettings ? (
        <InlineButton tone="muted" className="shrink-0 text-xs" onClick={onOpenSecretsSettings}>
          {t('Change storage…')}
        </InlineButton>
      ) : null}
    </SettingsFooter>
  )
}

type VaultSettled =
  | { id: string; entries: VaultEntrySummary[] }
  | { id: string; error: unknown }

function useVaultState(profileId: string) {
  const [settled, setSettled] = useState<VaultSettled | null>(null)
  const [reloading, setReloading] = useState(false)
  const [revealed, setRevealed] = useState<Record<string, VaultEntryRevealed>>({})
  const [revealingId, setRevealingId] = useState<string | null>(null)
  const [dialogOpen, setDialogOpen] = useState(false)
  const [editing, setEditing] = useState<VaultEntryRevealed | null>(null)
  const [pendingDelete, setPendingDelete] = useState<VaultEntrySummary | null>(null)
  const profileIdRef = useRef(profileId)
  const genRef = useRef(0)
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const isCurrent = (targetId: string, gen: number) =>
    mountedRef.current && profileIdRef.current === targetId && genRef.current === gen

  const reload = () => {
    const targetId = profileId
    const gen = ++genRef.current
    setReloading(true)
    api.listVaultEntries(targetId).then(
      list => { if (isCurrent(targetId, gen)) setSettled({ id: targetId, entries: list }) },
      (e: unknown) => { if (isCurrent(targetId, gen)) { setSettled({ id: targetId, error: e }); showError(e) } },
    ).finally(() => { if (isCurrent(targetId, gen)) setReloading(false) })
  }

  useEffect(() => {
    profileIdRef.current = profileId
    const targetId = profileId
    const gen = ++genRef.current
    let active = true
    api.listVaultEntries(targetId).then(
      list => { if (active && isCurrent(targetId, gen)) { setSettled({ id: targetId, entries: list }); setRevealed({}) } },
      (e: unknown) => { if (active && isCurrent(targetId, gen)) setSettled({ id: targetId, error: e }) },
    )
    return () => { active = false; genRef.current += 1 }
  }, [profileId])

  const current = settled?.id === profileId ? settled : null
  const entries = current && 'entries' in current ? current.entries : []
  const loadError = current && 'error' in current ? current.error : null
  const loading = current === null || reloading

  const toggleReveal = (entryId: string) => {
    if (revealed[entryId]) {
      setRevealed(prev => { const next = { ...prev }; delete next[entryId]; return next })
      return
    }
    const targetId = profileId
    const gen = genRef.current
    setRevealingId(entryId)
    api.revealVaultEntry(targetId, entryId).then(
      full => { if (isCurrent(targetId, gen)) setRevealed(prev => ({ ...prev, [entryId]: full })) },
      (e: unknown) => { if (isCurrent(targetId, gen)) showError(e) },
    ).finally(() => { if (mountedRef.current && profileIdRef.current === targetId) setRevealingId(curr => (curr === entryId ? null : curr)) })
  }

  const openEdit = (entryId: string) => {
    const targetId = profileId
    const gen = genRef.current
    api.revealVaultEntry(targetId, entryId).then(
      full => { if (isCurrent(targetId, gen)) { setEditing(full); setDialogOpen(true) } },
      (e: unknown) => { if (isCurrent(targetId, gen)) showError(e) },
    )
  }

  const copyField = (entryId: string, field: VaultCopyField) => {
    api.copyVaultField(profileId, entryId, field).then(
      () => showToast(field === 'username' ? t('Copied') : t('Copied (clears in 30s)')),
      (e: unknown) => showError(e),
    )
  }

  const confirmDelete = () => {
    if (!pendingDelete) return
    const target = pendingDelete
    const targetId = profileId
    const gen = genRef.current
    setPendingDelete(null)
    api.deleteVaultEntry(targetId, target.id).then(
      () => {
        notifyVaultChanged(targetId)
        if (!isCurrent(targetId, gen)) return
        setSettled(prev => (prev?.id === targetId && 'entries' in prev
          ? { id: targetId, entries: prev.entries.filter(e => e.id !== target.id) }
          : prev))
        setRevealed(prev => { const next = { ...prev }; delete next[target.id]; return next })
      },
      (e: unknown) => { if (isCurrent(targetId, gen)) showError(e) },
    )
  }

  const onSaved = (summary: VaultEntrySummary) => {
    setEditing(null)
    setRevealed(prev => { const next = { ...prev }; delete next[summary.id]; return next })
    notifyVaultChanged(profileId)
    reload()
  }

  const onImportedAll = (list: VaultEntrySummary[]) => {
    setSettled({ id: profileId, entries: list })
    setRevealed({})
    notifyVaultChanged(profileId)
  }

  return {
    entries, loadError, loading, reload, revealed, revealingId, dialogOpen, setDialogOpen,
    editing, setEditing, pendingDelete, setPendingDelete,
    toggleReveal, openEdit, copyField, confirmDelete, onSaved, onImportedAll,
  }
}

function VaultEntriesBody({
  profileId, loading, loadError, onRetry, totalCount, filtered, page, resetKey, onPage,
  revealed, revealingId, onToggleReveal, onCopy, onEdit, onDelete,
}: {
  profileId: string
  loading: boolean
  loadError: unknown
  onRetry: () => void
  totalCount: number
  filtered: readonly VaultEntrySummary[]
  page: number
  resetKey: string
  onPage: (page: number) => void
  revealed: Record<string, VaultEntryRevealed>
  revealingId: string | null
  onToggleReveal: (id: string) => void
  onCopy: (id: string, field: VaultCopyField) => void
  onEdit: (id: string) => void
  onDelete: (entry: VaultEntrySummary) => void
}) {
  if (loading) {
    return (
      <SettingsRowsSkeleton rows={3} icon={false} description control="actions" label={t('Loading vault…')} />
    )
  }
  if (loadError !== null) {
    return (
      <SettingsNote>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <FailureNote error={loadError} />
          <Button size="xs" variant="outline" onClick={onRetry}>{t('Retry')}</Button>
        </div>
      </SettingsNote>
    )
  }
  if (totalCount === 0) {
    return (
      <SettingsNote>
        <div className="flex min-h-7 flex-wrap items-baseline gap-x-2 gap-y-0.5 text-xs text-muted-foreground">
          <span className="font-medium text-foreground">{t('Vault is empty')}</span>
          <span>{t('Store passwords, API tokens, 2FA codes, and recovery notes scoped strictly to this profile.')}</span>
        </div>
      </SettingsNote>
    )
  }
  if (filtered.length === 0) {
    return (
      <SettingsNote>
        <p className="py-4 text-center text-xs text-muted-foreground">
          {t('No vault entries match your search.')}
        </p>
      </SettingsNote>
    )
  }
  const totpEntries = filtered.filter(e => e.hasTotp)
  const otherEntries = filtered.filter(e => !e.hasTotp)
  const paged = slicePage(otherEntries, page, INLINE_PAGE_SIZE)
  const renderRow = (entry: VaultEntrySummary) => (
    <VaultEntryRow key={entry.id} profileId={profileId} entry={entry}
      revealed={revealed[entry.id] ?? null} revealing={revealingId === entry.id}
      onToggleReveal={onToggleReveal} onCopy={onCopy} onEdit={onEdit} onDelete={onDelete} />
  )
  return (
    <>
      {totpEntries.length > 0 ? (
        <div data-vault-group="totp">
          <div className="px-4 pt-2.5 pb-1 text-2xs font-medium uppercase tracking-[0.08em] text-muted-foreground">
            {t('2FA')}
          </div>
          {totpEntries.map(renderRow)}
        </div>
      ) : null}
      {otherEntries.length > 0 ? (
        <div data-vault-group="logins">
          {totpEntries.length > 0 ? (
            <div className="px-4 pt-2.5 pb-1 text-2xs font-medium uppercase tracking-[0.08em] text-muted-foreground">
              {t('Logins')}
            </div>
          ) : null}
          <PaginatedBody active={paged.totalPages > 1} isFullPage={paged.items.length === INLINE_PAGE_SIZE} suspendLock={Object.keys(revealed).length > 0} page={paged.page} resetKey={resetKey}>
            {paged.items.map(renderRow)}
          </PaginatedBody>
          <PaginationBar
            page={paged.page}
            totalPages={paged.totalPages}
            from={paged.from}
            to={paged.to}
            total={otherEntries.length}
            label={t('Vault entries pages')}
            onPage={next => onPage(clampPage(next, paged.totalPages))}
          />
        </div>
      ) : null}
    </>
  )
}

function VaultDeleteDialog({ pending, onClose, onConfirm }: {
  pending: VaultEntrySummary | null
  onClose: () => void
  onConfirm: () => void
}) {
  return (
    <ConfirmDialog open={pending !== null} title={t('Delete vault entry?')} action={t('Delete')}
      cancel={t('Cancel')} destructive onClose={onClose} onConfirm={onConfirm}>
      {pending ? (
        <span><VisibleText text={t('Remove «{label}» from this profile’s vault? This cannot be undone.', { label: pending.label })} /></span>
      ) : null}
    </ConfirmDialog>
  )
}

export function VaultSection({ profile, onOpenSecretsSettings, hideTitle = false }: {
  profile: ProfileDetail
  onOpenSecretsSettings?: () => void
  /** Suppress the section title when a parent `ModuleDetailHeader` already names it. */
  hideTitle?: boolean
}) {
  const [query, setQuery] = useState('')
  const [page, setPage] = useState(1)
  const [prevProfileId, setPrevProfileId] = useState(profile.id)
  if (profile.id !== prevProfileId) {
    setPrevProfileId(profile.id)
    setQuery('')
    setPage(1)
  }
  const vault = useVaultState(profile.id)
  const q = query.trim().toLowerCase()
  const filtered = q
    ? vault.entries.filter(e =>
        e.label.toLowerCase().includes(q)
        || e.username.toLowerCase().includes(q)
        || (e.url?.toLowerCase().includes(q) ?? false))
    : vault.entries
  const otherCount = filtered.filter(e => !e.hasTotp).length
  const maxPage = pageCount(otherCount, INLINE_PAGE_SIZE)
  if (!vault.loading && page > maxPage) {
    setPage(maxPage)
  }

  const hasBrowser = profile.components.includes('browser')
  const openAdd = () => { vault.setEditing(null); vault.setDialogOpen(true) }

  return (
    <div className="flex flex-col gap-8">
      <SettingsSection
        title={hideTitle ? undefined : t('Vault')}
        icon={hideTitle ? undefined : <KeyRoundIcon aria-hidden />}
        headerAction={
          <Button size="xs" variant="outline" onClick={openAdd}><PlusIcon aria-hidden />{t('Add entry')}</Button>
        }
      >
        {vault.entries.length > 0 ? (
          <SettingsNote>
            <InputGroup>
              <InputGroupAddon align="inline-start">
                <SearchIcon aria-hidden className="size-4 text-muted-foreground" />
              </InputGroupAddon>
              <InputGroupInput aria-label={t('Search vault')} placeholder={t('Search entries…')} value={query}
                onChange={e => { setQuery(e.currentTarget.value); setPage(1) }} />
            </InputGroup>
          </SettingsNote>
        ) : null}

        <VaultEntriesBody profileId={profile.id} loading={vault.loading} loadError={vault.loadError}
          onRetry={vault.reload} totalCount={vault.entries.length} filtered={filtered} page={page}
          resetKey={`${profile.id}:${q}`} onPage={setPage} revealed={vault.revealed} revealingId={vault.revealingId}
          onToggleReveal={vault.toggleReveal} onCopy={vault.copyField} onEdit={vault.openEdit}
          onDelete={vault.setPendingDelete} />

        <VaultStorageFooter onOpenSecretsSettings={onOpenSecretsSettings} />
      </SettingsSection>

      {hasBrowser ? (
        <BrowserLoginsCard profileId={profile.id} machineRunning={profile.state === 'running'}
          onSavedToVault={vault.onSaved} onImportedAll={vault.onImportedAll} />
      ) : null}

      <VaultEntryDialog open={vault.dialogOpen} profileId={profile.id} editing={vault.editing}
        onOpenChange={open => { vault.setDialogOpen(open); if (!open) vault.setEditing(null) }}
        onSaved={vault.onSaved} />

      <VaultDeleteDialog pending={vault.pendingDelete} onClose={() => vault.setPendingDelete(null)} onConfirm={vault.confirmDelete} />
    </div>
  )
}
