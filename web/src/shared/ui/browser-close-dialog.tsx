/* Confirmation modal when clicking Close on the browser toolbar while the
   preference is `'ask'`. Offers «Hide instead» (keeps open tabs running in the
   background) vs «Close browser» (stops the guest browser process), with an
   optional «Remember my choice» checkbox synced across windows. */
import { useState } from 'react'

import { writeBrowserCloseBehavior } from '~/shared/browser-close-pref'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'

export function BrowserCloseDialog({
  open,
  onOpenChange,
  onConfirmClose,
  onHideInstead,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  onConfirmClose: () => void
  onHideInstead: () => void
}) {
  const [remember, setRemember] = useState(false)
  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) setRemember(false)
  }

  const hide = () => {
    if (remember) writeBrowserCloseBehavior('hide')
    onOpenChange(false)
    onHideInstead()
  }

  const close = () => {
    if (remember) writeBrowserCloseBehavior('close')
    onOpenChange(false)
    onConfirmClose()
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-md">
        <DialogHeader>
          <DialogTitle>{t('Close browser?')}</DialogTitle>
          <DialogDescription>
            {t('Closing stops the browser process inside this profile. Hiding keeps all open tabs running in the background.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel scrollFade={false}>
          <label className="flex cursor-pointer items-center gap-2 text-xs text-muted-foreground select-none">
            <Checkbox checked={remember} onCheckedChange={v => setRemember(Boolean(v))} />
            <span>{t('Remember my choice')}</span>
          </label>
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button variant="outline" onClick={hide}>{t('Hide instead')}</Button>
          <Button variant="destructive" onClick={close}>{t('Close browser')}</Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
