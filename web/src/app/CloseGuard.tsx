/* A terminal's tab that closes ends its shell: while one runs it asks
   first (the terminal's «Ask before closing» setting). */
import { t } from '~/shared/i18n'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'

import { stopAsking, useClosing } from './workspace-mode-store'

export function CloseGuard() {
  const asking = useClosing()
  return (
    <ConfirmDialog open={asking !== null} destructive title={t('End the shell?')} action={t('End the shell')}
      onClose={stopAsking} onConfirm={() => asking?.run()}>
      {t('What runs in it stops with it.')}
    </ConfirmDialog>
  )
}
