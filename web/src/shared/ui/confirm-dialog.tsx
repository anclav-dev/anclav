/* Confirming a dangerous action — with our own window, not the system
   `window.confirm`.

   The look is T3's confirmation (`AlertDialog`, like «Erase
   conversation?»): the question as a title, one or two sentences about
   the consequences, «Cancel» and an action button with the same verb as
   the button that opened the window (Geist Button: «Verb + Noun»,
   `type="error"` for destructive ones). Cancel — the button, Esc or a
   click outside. */
import type { ReactNode } from 'react'

import {
  AlertDialog, AlertDialogClose, AlertDialogDescription, AlertDialogFooter,
  AlertDialogHeader, AlertDialogPopup, AlertDialogTitle,
} from '~/shared/ui/alert-dialog'
import { Button } from '~/shared/ui/button'
import { t } from '~/shared/i18n'

export function ConfirmDialog({ open, title, children, action, cancel = t('Cancel'), destructive = false, discouraged = false, onClose, onCancel, onConfirm }: {
  open: boolean
  title: ReactNode
  children: ReactNode
  /** The action button caption — a verb and what: «Clear shared policy». */
  action: string
  /** The refusal caption, if «Cancel» is not the right word («Leave as
   *  is»). */
  cancel?: string
  destructive?: boolean
  /** The action is advised against: «Cancel» is the main button (and the
   *  one focused), the action a plain one. */
  discouraged?: boolean
  onClose: () => void
  /** Called only when dismissed or cancelled (Cancel button, Esc, backdrop click), never on confirm. */
  onCancel?: () => void
  onConfirm: () => void
}) {
  return (
    <AlertDialog open={open} onOpenChange={next => { if (!next) { onCancel?.(); onClose() } }}>
      <AlertDialogPopup>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <AlertDialogDescription>{children}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          {discouraged ? (
            <>
              <Button variant="outline" onClick={() => { onClose(); onConfirm() }}>{action}</Button>
              <AlertDialogClose render={<Button variant="default" data-slot="dialog-action" />}>{cancel}</AlertDialogClose>
            </>
          ) : (
            <>
              <AlertDialogClose render={<Button variant="outline" />}>{cancel}</AlertDialogClose>
              <Button variant={destructive ? 'destructive' : 'default'} onClick={() => { onClose(); onConfirm() }}>
                {action}
              </Button>
            </>
          )}
        </AlertDialogFooter>
      </AlertDialogPopup>
    </AlertDialog>
  )
}
