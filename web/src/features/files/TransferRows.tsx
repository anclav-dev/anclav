/* Transfers under way, at the bottom of the right-panel file explorer: what
   moves which way, a thin progress bar with how far it is, and a cross that
   cancels it. Compact two-line stack so it reads cleanly inside the narrow
   panel. */
import { DownloadIcon, UploadIcon, XIcon } from 'lucide-react'

import { t } from '~/shared/i18n'

import { IconButton } from '~/shared/ui/button'
import { Progress } from '~/shared/ui/progress'

import type { Transfer } from './transfers'
import { FullText, Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

export function TransferRows({ transfers, onCancel }: { transfers: Transfer[]; onCancel: (id: string) => void }) {
  if (transfers.length === 0) return null
  return (
    <div className="flex shrink-0 flex-col divide-y divide-border/60 border-t border-border/60">
      {transfers.map(x => {
        const value = x.total ? x.done / x.total : null
        const how = x.total === null
          ? sizeText(x.done)
          : t('{done} of {total}', { done: sizeText(x.done), total: sizeText(x.total) })
        const Icon = x.direction === 'down' ? DownloadIcon : UploadIcon
        return (
          <div key={x.id} className="flex flex-col gap-1 px-2.5 py-2 text-xs animate-section-in motion-reduce:animate-none">
            <div className="flex min-w-0 items-center gap-1.5">
              <Hint text={x.direction === 'down' ? t('Coming to this computer') : t('Going into the machine')}>
                <Icon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
              </Hint>
              <FullText text={x.name} className="flex-1 text-foreground" />
              <span className="shrink-0 text-2xs text-muted-foreground tabular-nums">{how}</span>
              <IconButton label={t('Cancel')} hint={t('Stop copying this one')} onClick={() => onCancel(x.id)}><XIcon aria-hidden /></IconButton>
            </div>
            <Progress value={value} label={how} />
          </div>
        )
      })}
    </div>
  )
}
