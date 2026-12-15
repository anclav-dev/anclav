/* One manual encrypted Profile Vault row with a compact clickable TOTP chip,
   one primary action («Copy password»), and a «⋯» menu for secondary actions
   (docs/DESIGN.md §13; `VaultSection.tsx`). */
import { CopyIcon, EllipsisIcon, EyeIcon, EyeOffIcon, PencilIcon, Trash2Icon } from 'lucide-react'

import {
  type VaultCopyField, type VaultEntryRevealed, type VaultEntrySummary,
} from '~/shared/api'
import { formatTotpCode, useLiveTotp } from '~/shared/hooks/useLiveTotp'
import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from '~/shared/ui/menu'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

function LiveTotpChip({
  profileId,
  entryId,
  updatedAtUnix,
  onCopy,
}: {
  profileId: string
  entryId: string
  updatedAtUnix: number
  onCopy: () => void
}) {
  const totp = useLiveTotp(profileId, entryId, updatedAtUnix)
  if (!totp) return null

  return (
    <Button size="xs" variant="ghost" aria-label={t('Copy 2FA code')} onClick={onCopy}>
      <span className="font-mono text-xs font-medium tracking-wider text-foreground tabular-nums">
        {formatTotpCode(totp.code)}
      </span>
      <span className="text-2xs text-muted-foreground tabular-nums">{totp.remainingSecs}s</span>
    </Button>
  )
}

export function VaultEntryRow({
  profileId,
  entry,
  revealed,
  revealing,
  onToggleReveal,
  onCopy,
  onEdit,
  onDelete,
}: {
  profileId: string
  entry: VaultEntrySummary
  revealed: VaultEntryRevealed | null
  revealing: boolean
  onToggleReveal: (id: string) => void
  onCopy: (id: string, field: VaultCopyField) => void
  onEdit: (id: string) => void
  onDelete: (entry: VaultEntrySummary) => void
}) {
  return (
    <div className="flex flex-col gap-2.5 px-3 py-3 sm:px-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex items-baseline gap-2">
            <span className="truncate text-sm font-medium text-foreground">
              <VisibleText text={entry.label} />
            </span>
            {entry.url ? (
              <span className="truncate font-mono text-2xs text-muted-foreground">
                <VisibleText text={entry.url} />
              </span>
            ) : null}
          </div>
          {entry.username ? (
            <span className="truncate font-mono text-xs text-muted-foreground">
              <VisibleText text={entry.username} />
            </span>
          ) : null}
        </div>
        <div className="flex items-center gap-1.5">
          {entry.hasTotp ? (
            <LiveTotpChip
              profileId={profileId}
              entryId={entry.id}
              updatedAtUnix={entry.updatedAtUnix}
              onCopy={() => onCopy(entry.id, 'totp')}
            />
          ) : null}
          {entry.hasSecret ? (
            <Button size="xs" variant="outline" onClick={() => onCopy(entry.id, 'secret')}>
              <CopyIcon aria-hidden />
              {t('Copy password')}
            </Button>
          ) : null}
          <Menu>
            <MenuTrigger
              render={<IconButton size="icon-xs" variant="ghost-muted" label={t('More actions')} />}
            >
              {revealing ? <Spinner /> : <EllipsisIcon aria-hidden />}
            </MenuTrigger>
            <MenuPopup align="end">
              <MenuItem disabled={revealing} onClick={() => onToggleReveal(entry.id)}>
                {revealed ? <EyeOffIcon aria-hidden /> : <EyeIcon aria-hidden />}
                {revealed ? t('Hide entry') : t('Reveal entry')}
              </MenuItem>
              {entry.username ? (
                <MenuItem onClick={() => onCopy(entry.id, 'username')}>
                  <CopyIcon aria-hidden />
                  {t('Copy username')}
                </MenuItem>
              ) : null}
              <MenuItem onClick={() => onEdit(entry.id)}>
                <PencilIcon aria-hidden />
                {t('Edit entry')}
              </MenuItem>
              <MenuSeparator />
              <MenuItem variant="destructive" onClick={() => onDelete(entry)}>
                <Trash2Icon aria-hidden />
                {t('Delete entry')}
              </MenuItem>
            </MenuPopup>
          </Menu>
        </div>
      </div>

      {revealed ? (
        <div className="flex flex-col gap-2 border-t border-border/60 pt-2.5 text-xs">
          {revealed.secret ? (
            <div className="flex items-center justify-between gap-2">
              <div className="flex min-w-0 flex-col gap-0.5">
                <span className="text-2xs text-muted-foreground">{t('Password or secret')}</span>
                <span className="break-all font-mono text-foreground"><VisibleText text={revealed.secret} /></span>
              </div>
              <IconButton size="icon-xs" label={t('Copy password')} onClick={() => onCopy(entry.id, 'secret')}>
                <CopyIcon aria-hidden />
              </IconButton>
            </div>
          ) : null}
          {revealed.notes ? (
            <div className="flex items-start justify-between gap-2 border-t border-border/60 pt-2">
              <div className="flex min-w-0 flex-col gap-0.5">
                <span className="text-2xs text-muted-foreground">{t('Notes or recovery codes')}</span>
                <pre className="whitespace-pre-wrap break-all font-mono text-foreground">
                  <VisibleText text={revealed.notes} />
                </pre>
              </div>
              <IconButton size="icon-xs" label={t('Copy notes')} onClick={() => onCopy(entry.id, 'notes')}>
                <CopyIcon aria-hidden />
              </IconButton>
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}
