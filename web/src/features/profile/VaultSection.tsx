/* Per-profile encrypted Vault section (`ModulesSection.tsx`):
   - Manual entries stored encrypted inside this profile's secret store item
     (never sent to the VM, never shared across profiles).
   - List returns redacted metadata only; secrets reveal on demand one entry at
     a time, and secret copies auto-clear the clipboard after 30 seconds.
   - Live RFC 6238 TOTP code badge with ticking progress bar & 1-click Copy.
   - Read-only «From this profile's browser» saved logins card below when
     Camoufox is installed. */
import { useEffect, useState } from 'react'
import { KeyRoundIcon, PlusIcon, SearchIcon, ShieldCheckIcon } from 'lucide-react'

import {
  api, type ProfileDetail, type StoreKind, type VaultCopyField, type VaultEntryRevealed, type VaultEntrySummary,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { slicePage } from '~/shared/lib/pagination'
import { Button, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { InputGroup, InputGroupAddon, InputGroupInput } from '~/shared/ui/input-group'
import { PaginationBar } from '~/shared/ui/pagination'
import { SettingsFooter, SettingsNote, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { StoreIcon } from '~/shared/ui/store-icons'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserLoginsCard } from './BrowserLoginsCard'
import { VaultEntryDialog } from './VaultEntryDialog'
import { VaultEntryRow } from './VaultEntryRow'

const VAULT_PAGE_SIZE = 6

function vaultStoreLabel(kind: StoreKind): string {
  return kind === 'keychain' ? t('macOS Keychain') : kind === '1password' ? '1Password' : 'Bitwarden'
}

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
            <span>{t('Stored in Secret Store ({store})', { store: vaultStoreLabel(storeKind) })}</span>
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

function useVaultState(profileId: string) {
  const [entries, setEntries] = useState<VaultEntrySummary[]>([])
  const [loadedFor, setLoadedFor] = useState<string | null>(null)
  const [reloading, setReloading] = useState(false)
  const [revealed, setRevealed] = useState<Record<string, VaultEntryRevealed>>({})
  const [revealingId, setRevealingId] = useState<string | null>(null)
  const [dialogOpen, setDialogOpen] = useState(false)
  const [editing, setEditing] = useState<VaultEntryRevealed | null>(null)
  const [pendingDelete, setPendingDelete] = useState<VaultEntrySummary | null>(null)

  const reload = () => {
    setReloading(true)
    api.listVaultEntries(profileId).then(
      list => {
        setEntries(list)
        setLoadedFor(profileId)
      },
      (e: unknown) => showError(e),
    ).finally(() => setReloading(false))
  }

  useEffect(() => {
    let active = true
    api.listVaultEntries(profileId).then(
      list => {
        if (!active) return
        setEntries(list)
        setRevealed({})
        setLoadedFor(profileId)
      },
      (e: unknown) => {
        if (!active) return
        showError(e)
        setLoadedFor(profileId)
      },
    )
    return () => { active = false }
  }, [profileId])

  const loading = loadedFor !== profileId || reloading

  const toggleReveal = (entryId: string) => {
    if (revealed[entryId]) {
      setRevealed(prev => {
        const next = { ...prev }
        delete next[entryId]
        return next
      })
      return
    }
    setRevealingId(entryId)
    api.revealVaultEntry(profileId, entryId).then(
      full => setRevealed(prev => ({ ...prev, [entryId]: full })),
      (e: unknown) => showError(e),
    ).finally(() => setRevealingId(curr => (curr === entryId ? null : curr)))
  }

  const openEdit = (entryId: string) => {
    api.revealVaultEntry(profileId, entryId).then(
      full => {
        setEditing(full)
        setDialogOpen(true)
      },
      (e: unknown) => showError(e),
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
    setPendingDelete(null)
    api.deleteVaultEntry(profileId, target.id).then(
      () => {
        setEntries(prev => prev.filter(e => e.id !== target.id))
        setRevealed(prev => {
          const next = { ...prev }
          delete next[target.id]
          return next
        })
      },
      (e: unknown) => showError(e),
    )
  }

  const onSaved = (summary: VaultEntrySummary) => {
    setEditing(null)
    setRevealed(prev => {
      const next = { ...prev }
      delete next[summary.id]
      return next
    })
    reload()
  }

  const onImportedAll = (list: VaultEntrySummary[]) => {
    setEntries(list)
    setRevealed({})
    setLoadedFor(profileId)
  }

  return {
    entries, loading, revealed, revealingId, dialogOpen, setDialogOpen,
    editing, setEditing, pendingDelete, setPendingDelete,
    toggleReveal, openEdit, copyField, confirmDelete, onSaved, onImportedAll,
  }
}

function VaultEntriesBody({
  profileId,
  loading,
  totalCount,
  filtered,
  page,
  onPage,
  revealed,
  revealingId,
  onToggleReveal,
  onCopy,
  onEdit,
  onDelete,
}: {
  profileId: string
  loading: boolean
  totalCount: number
  filtered: readonly VaultEntrySummary[]
  page: number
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
      <SettingsNote>
        <RowsSkeleton rows={3} label={t('Loading vault…')} />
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
  const paged = slicePage(otherEntries, page, VAULT_PAGE_SIZE)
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
          {paged.items.map(renderRow)}
          <PaginationBar
            page={paged.page}
            totalPages={paged.totalPages}
            from={paged.from}
            to={paged.to}
            total={otherEntries.length}
            label={t('Vault entries pages')}
            onPage={onPage}
          />
        </div>
      ) : null}
    </>
  )
}

export function VaultSection({
  profile,
  onOpenSecretsSettings,
  hideTitle = false,
}: {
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

  const hasBrowser = profile.components.includes('browser')
  const openAdd = () => {
    vault.setEditing(null)
    vault.setDialogOpen(true)
  }

  return (
    <div className="flex flex-col gap-8">
      <SettingsSection
        title={hideTitle ? undefined : t('Vault')}
        icon={hideTitle ? undefined : <KeyRoundIcon aria-hidden />}
        headerAction={(
          <Button size="xs" variant="outline" onClick={openAdd}>
            <PlusIcon aria-hidden />
            {t('Add entry')}
          </Button>
        )}
      >
        {vault.entries.length > 0 ? (
          <SettingsNote>
            <InputGroup>
              <InputGroupAddon align="inline-start">
                <SearchIcon aria-hidden className="size-4 text-muted-foreground" />
              </InputGroupAddon>
              <InputGroupInput
                aria-label={t('Search vault')}
                placeholder={t('Search entries…')}
                value={query}
                onChange={e => { setQuery(e.currentTarget.value); setPage(1) }}
              />
            </InputGroup>
          </SettingsNote>
        ) : null}

        <VaultEntriesBody
          profileId={profile.id}
          loading={vault.loading}
          totalCount={vault.entries.length}
          filtered={filtered}
          page={page}
          onPage={setPage}
          revealed={vault.revealed}
          revealingId={vault.revealingId}
          onToggleReveal={vault.toggleReveal}
          onCopy={vault.copyField}
          onEdit={vault.openEdit}
          onDelete={vault.setPendingDelete}
        />

        <VaultStorageFooter onOpenSecretsSettings={onOpenSecretsSettings} />
      </SettingsSection>

      {hasBrowser ? (
        <BrowserLoginsCard
          profileId={profile.id}
          machineRunning={profile.state === 'running'}
          onSavedToVault={vault.onSaved}
          onImportedAll={vault.onImportedAll}
        />
      ) : null}

      <VaultEntryDialog
        open={vault.dialogOpen}
        profileId={profile.id}
        editing={vault.editing}
        onOpenChange={open => {
          vault.setDialogOpen(open)
          if (!open) vault.setEditing(null)
        }}
        onSaved={vault.onSaved}
      />

      <ConfirmDialog
        open={vault.pendingDelete !== null}
        title={t('Delete vault entry?')}
        action={t('Delete')}
        cancel={t('Cancel')}
        destructive
        onClose={() => vault.setPendingDelete(null)}
        onConfirm={vault.confirmDelete}
      >
        {vault.pendingDelete ? (
          <span>
            <VisibleText
              text={t('Remove «{label}» from this profile’s vault? This cannot be undone.', { label: vault.pendingDelete.label })}
            />
          </span>
        ) : null}
      </ConfirmDialog>
    </div>
  )
}
