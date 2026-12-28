/* Subcomponents for Settings → Proxies (`ProxyLibrarySection.tsx`):
   filter bar, header actions, inline add row (reusing `NewProxyLine`), and dialogs. */
import { ListPlusIcon, PlusIcon, RefreshCwIcon, Trash2Icon, XIcon } from 'lucide-react'

import type { DetectedLocalProxyView, ProxyProtocolChoice, SavedProxyView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { IpQualityModal } from '~/shared/ip-quality/IpQualityModal'
import { LocalVpnDetect } from '~/shared/local-vpn-detect'
import { BulkImportDialog } from '~/shared/proxy-bulk-import'
import { NewProxyLine } from '~/shared/proxy-pick'
import { Button, IconButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Hint } from '~/shared/ui/hint'
import { SearchInput } from '~/shared/ui/input-group'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { ProxyExportDialog } from './ProxyExportDialog'

export type ProxyStatusFilter = 'all' | 'working' | 'failed' | 'unchecked'

function statusFilterOptions(): SelectOption<ProxyStatusFilter>[] {
  return [
    { value: 'all', label: t('All') },
    { value: 'working', label: t('Working') },
    { value: 'failed', label: t('Failed') },
    { value: 'unchecked', label: t('Unchecked') },
  ]
}

export function ProxyLibraryFilterBar({ query, statusFilter, onQuery, onStatus }: {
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

export function ProxyLibraryAddRow({
  line, onLine, protocol, onProtocol, error, onSaved, onClose,
}: {
  line?: string
  onLine?: (next: string) => void
  protocol?: ProxyProtocolChoice
  onProtocol?: (next: ProxyProtocolChoice) => void
  error?: string
  onSaved: (proxy: SavedProxyView) => void
  onClose: () => void
}) {
  return (
    <div className="flex items-start justify-between gap-3 px-3 py-3 sm:px-4">
      <NewProxyLine className="w-full max-w-md" line={line} onLine={onLine}
        protocol={protocol} onProtocol={onProtocol} error={error} onSaved={onSaved} />
      <IconButton label={t('Close')} onClick={onClose}>
        <XIcon aria-hidden />
      </IconButton>
    </div>
  )
}

export function ProxyLibraryLocalRow({ proxies, onSaved, onRequireAuth }: {
  proxies: readonly SavedProxyView[]
  onSaved: (proxy: SavedProxyView) => void
  onRequireAuth: (item: DetectedLocalProxyView) => void
}) {
  return (
    <div className="px-3 py-2.5 sm:px-4">
      <LocalVpnDetect mode="library" savedProxies={proxies} onPick={onSaved} onRequireAuth={onRequireAuth} />
    </div>
  )
}

export function ProxyLibraryHeaderActions({
  totalCount,
  failedCount,
  checking,
  removingFailed,
  onRemoveFailed,
  onCheckAll,
  onAdd,
  onImport,
}: {
  totalCount: number
  failedCount: number
  checking: boolean
  removingFailed: boolean
  onRemoveFailed: () => void
  onCheckAll: () => void
  onAdd: () => void
  onImport: () => void
}) {
  return (
    <div className="flex items-center gap-2">
      {failedCount > 0 ? (
        <Hint wrap text={t('Delete every proxy that failed its last check; profiles keep their copy')}>
          <Button size="xs" variant="destructive-outline" disabled={removingFailed || checking} onClick={onRemoveFailed}>
            {removingFailed ? <Spinner /> : <Trash2Icon aria-hidden />}
            {t('Remove failed ({n})', { n: failedCount })}
          </Button>
        </Hint>
      ) : null}
      {totalCount > 0 ? (
        <Button size="xs" variant="outline" disabled={checking || removingFailed} onClick={onCheckAll}>
          {checking ? <Spinner /> : <RefreshCwIcon />}
          {t('Check all')}
        </Button>
      ) : null}
      <Button size="xs" variant="outline" onClick={onAdd}>
        <PlusIcon />
        {t('Add proxy')}
      </Button>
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

export function ProxyLibraryDialogs({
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
