/* What «Files» asks before it changes the machine: a delete, and an upload
   that would replace what is there. */
import type { FileEntry } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { VisibleText } from '~/shared/ui/visible-text'

/** Before a delete, and before an upload replaces what is there. */
export function Confirmations({ removing, pending, onRemoveClose, onRemove, onReplace }: {
  removing: FileEntry | null
  /** The names an upload would replace. */
  pending: string[] | null
  onRemoveClose: () => void
  onRemove: () => void
  onReplace: (replace: boolean) => void
}) {
  return (
    <>
      <ConfirmDialog open={removing !== null} title={t('Delete it from the machine?')} action={t('Delete')} destructive
        onClose={onRemoveClose} onConfirm={onRemove}>
        <VisibleText text={removing?.name ?? ''} />
        {removing?.kind === 'folder' && !removing.link ? ` — ${t('the folder with everything in it.')}` : ''}
      </ConfirmDialog>
      <ConfirmDialog open={pending !== null} title={t('Replace what is there?')} action={t('Replace')}
        onClose={() => {}} onCancel={() => onReplace(false)} onConfirm={() => onReplace(true)}>
        {tn(pending?.length ?? 0, {
          one: '{n} name is in this folder already:',
          other: '{n} names are in this folder already:',
        })}{' '}
        <VisibleText text={pending?.join(', ') ?? ''} />
      </ConfirmDialog>
    </>
  )
}
