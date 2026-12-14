/* Asked when the browser is opened on a machine that runs an older image than
   the current one: the new image may carry a better browser, but only a
   restart brings it. «Open as it is» goes on with what the machine has. */
import { t } from '~/shared/i18n'
import {
  AlertDialog, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogPopup, AlertDialogTitle,
} from '~/shared/ui/alert-dialog'
import { Button } from '~/shared/ui/button'

export function BrowserUpdateDialog({ open, onClose, onRestart, onOpen }: {
  open: boolean
  onClose: () => void
  /** Restarts the machine (the ending guard may ask first). */
  onRestart: () => void
  /** Opens the browser on the machine as it is. */
  onOpen: () => void
}) {
  return (
    <AlertDialog open={open} onOpenChange={next => { if (!next) onClose() }}>
      <AlertDialogPopup>
        <AlertDialogHeader>
          <AlertDialogTitle>{t('The browser is updated in the new image — restart the machine now?')}</AlertDialogTitle>
          <AlertDialogDescription>{t('The machine runs the image it started with: a restart brings the new one.')}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <Button variant="outline" onClick={() => { onClose(); onOpen() }}>{t('Open as it is')}</Button>
          <Button onClick={() => { onClose(); onRestart() }}>{t('Restart')}</Button>
        </AlertDialogFooter>
      </AlertDialogPopup>
    </AlertDialog>
  )
}
