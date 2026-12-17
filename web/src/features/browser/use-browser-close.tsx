/* «✕» on a profile's browser in the work area (its own window's «✕» only
   returns it to the app, `BrowserWindow`): it stops the browser at once — its
   tabs come back at its next start — unless
   the profile's «Restore the last session» is off. Then closing would lose
   its open tabs, so it asks first. The setting is read when «✕» is clicked,
   so a change made meanwhile in the profile's settings counts. */
import { useState, type ReactNode } from 'react'

import { api } from '~/shared/api'
import { t } from '~/shared/i18n'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'

/** `request` for «✕»; `dialog` to render beside it. */
export function useBrowserClose({ profileId, close }: { profileId: string; close: () => void }): {
  request: () => void
  dialog: ReactNode
} {
  const [asking, setAsking] = useState(false)
  const request = () => {
    api.browserState(profileId).then(state => {
      if (state.restoreSession === false && state.run !== null) setAsking(true)
      else close()
    }, close)
  }
  const dialog = (
    <ConfirmDialog
      open={asking}
      title={t('Close the browser?')}
      action={t('Close browser')}
      destructive
      onClose={() => setAsking(false)}
      onConfirm={close}
    >
      {t('«Restore the last session» is off for this profile: its open tabs will not come back.')}
    </ConfirmDialog>
  )
  return { request, dialog }
}
