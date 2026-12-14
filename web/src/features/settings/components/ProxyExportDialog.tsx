/* Settings → Network → Saved proxies → Export… modal.
   Lets the user pick the output format (URL, host:port:user:pass,
   user:pass@host:port, host:port@user:pass, curl, JSON), inspect a masked
   preview (`••••••••`), and copy the real credentials directly from the Rust
   Secret Store onto the OS clipboard without exposing the password to JS. */
import { useMemo, useState } from 'react'
import { CheckIcon, CopyIcon, LockIcon } from 'lucide-react'

import { api, type ProxyExportFormat, type SavedProxyView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import {
  DEFAULT_PROXY_EXPORT_FORMAT, formatProxyPreview, isProxyExportFormat, PROXY_EXPORT_OPTIONS,
} from '~/shared/proxy-export-format'
import { readStored, STORAGE_KEYS, writeStored } from '~/shared/storage'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { ListRowButton } from '~/shared/ui/list-row'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

function readInitialFormat(): ProxyExportFormat {
  const saved = readStored(STORAGE_KEYS.proxyExportFormat)
  return isProxyExportFormat(saved) ? saved : DEFAULT_PROXY_EXPORT_FORMAT
}

function FormatOptionList({ format, onPick }: {
  format: ProxyExportFormat
  onPick: (next: ProxyExportFormat) => void
}) {
  return (
    <div
      role="radiogroup"
      aria-label={t('Format')}
      className="divide-y divide-border/60 overflow-hidden rounded-md border border-border/60 bg-card"
    >
      {PROXY_EXPORT_OPTIONS.map(opt => {
        const selected = format === opt.id
        return (
          <ListRowButton
            key={opt.id}
            flush
            size="picker"
            selected={selected}
            role="radio"
            aria-checked={selected}
            className="gap-2.5 px-3 py-2 text-xs"
            leading={(
              <span
                aria-hidden
                className={cn(
                  'flex size-4 shrink-0 items-center justify-center text-primary transition-[opacity,transform] duration-press ease-out',
                  selected ? 'scale-100 opacity-100' : 'scale-50 opacity-0',
                )}
              >
                <CheckIcon className="size-3.5" />
              </span>
            )}
            label={(
              <span
                className={cn(
                  'transition-colors duration-press',
                  opt.mono && 'font-mono',
                  selected ? 'font-medium text-foreground' : 'text-muted-foreground',
                )}
              >
                {opt.label}
              </span>
            )}
            trailing={opt.pattern ? (
              <span className="min-w-0 truncate font-mono text-2xs text-muted-foreground">
                {opt.pattern}
              </span>
            ) : undefined}
            onClick={() => onPick(opt.id)}
          />
        )
      })}
    </div>
  )
}

export function ProxyExportDialog({ proxy, onClose }: {
  proxy: SavedProxyView | null
  onClose: () => void
}) {
  const [format, setFormat] = useState<ProxyExportFormat>(readInitialFormat)
  const [copying, setCopying] = useState(false)

  const preview = useMemo(
    () => (proxy ? formatProxyPreview(proxy, format) : ''),
    [proxy, format],
  )

  const pickFormat = (next: ProxyExportFormat) => {
    setFormat(next)
    writeStored(STORAGE_KEYS.proxyExportFormat, next)
  }

  const copy = async () => {
    if (!proxy || copying) return
    setCopying(true)
    try {
      const res = await api.copyProxyExport(proxy.id, format)
      showToast(
        res.ephemeral ? t('Copied proxy · clears in 30s') : t('Copied proxy'),
        'success',
      )
      onClose()
    } catch (e: unknown) {
      showError(e)
    } finally {
      setCopying(false)
    }
  }

  const subtitle = proxy
    ? (proxy.name ? `${proxy.name} · ${proxy.endpoint}` : proxy.endpoint)
    : ''

  return (
    <Dialog open={proxy !== null} onOpenChange={open => { if (!open) onClose() }}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>{t('Export proxy')}</DialogTitle>
          <DialogDescription className="font-mono">
            {subtitle ? <VisibleText text={subtitle} /> : null}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel className="flex flex-col gap-4">
          <div className="flex flex-col gap-1.5">
            <span className="text-2xs font-medium text-muted-foreground">{t('Format')}</span>
            <FormatOptionList format={format} onPick={pickFormat} />
          </div>

          <div className="flex flex-col gap-1.5">
            <span className="text-2xs font-medium text-muted-foreground">{t('Preview')}</span>
            <pre
              data-slot="proxy-export-preview"
              className="overflow-x-auto rounded-md border border-border/60 bg-field px-3 py-2 font-mono text-xs whitespace-pre-wrap [overflow-wrap:anywhere] text-foreground"
            >
              <VisibleText text={preview} />
            </pre>
            {proxy?.hasPassword ? (
              <span className="flex items-center gap-1.5 text-2xs text-muted-foreground">
                <LockIcon aria-hidden className="size-3 shrink-0" />
                <span>{t('Password is copied directly from Secret Store and clears from clipboard after 30 s.')}</span>
              </span>
            ) : null}
          </div>
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button data-slot="dialog-action" disabled={!proxy || copying} onClick={() => { void copy() }}>
            {copying ? <Spinner /> : <CopyIcon aria-hidden />}
            {t('Copy', undefined, 'ru2')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
