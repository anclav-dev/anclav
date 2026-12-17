/* The one «Restart the machine?» question of the app (docs/DESIGN.md): a
   running machine that takes a change only when it starts again is never
   told to restart. The person is asked; «Restart» hands the held change back
   (`onRestart`: saved, then the machine restarts itself), «Cancel» drops it
   (`onCancel`) and nothing changes. Every setting that needs it asks here. */
import { useState, type ReactNode } from 'react'

import { t } from '~/shared/i18n'
import {
  AlertDialog, AlertDialogClose, AlertDialogDescription, AlertDialogFooter,
  AlertDialogHeader, AlertDialogPopup, AlertDialogTitle,
} from '~/shared/ui/alert-dialog'
import { Button } from '~/shared/ui/button'

export function useRestartAsk<T>({ onRestart, onCancel }: {
  /** The held change, confirmed: save it with a restart. */
  onRestart: (held: T) => void
  /** The question closed without «Restart» (never fired when «Restart» is confirmed). */
  onCancel?: () => void
}): { ask: (held: T) => void; asking: boolean; dialog: (why: ReactNode) => ReactNode } {
  const [held, setHeld] = useState<{ value: T } | null>(null)
  const cancel = () => {
    setHeld(null)
    onCancel?.()
  }
  const confirm = () => {
    const next = held
    setHeld(null)
    if (next) onRestart(next.value)
  }
  const dialog = (why: ReactNode) => (
    <AlertDialog open={held !== null} onOpenChange={next => { if (!next) cancel() }}>
      <AlertDialogPopup>
        <AlertDialogHeader>
          <AlertDialogTitle>{t('Restart the machine?')}</AlertDialogTitle>
          <AlertDialogDescription>{why}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogClose render={<Button variant="outline" />}>{t('Cancel')}</AlertDialogClose>
          <Button variant="default" onClick={confirm}>{t('Restart')}</Button>
        </AlertDialogFooter>
      </AlertDialogPopup>
    </AlertDialog>
  )
  return { ask: value => setHeld({ value }), asking: held !== null, dialog }
}
