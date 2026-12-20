/* A stop or a restart ends what runs in the machine: while a shell or an
   install runs there, it asks first. One gate for the button, the shortcut,
   the right click and «Restart». */
import { useCallback, useState, type ReactNode } from 'react'

import { shellRuns } from '~/features/terminal'

import { t } from '~/shared/i18n'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'

import { machineWorks } from './machine-work'

type Ending = { shell: boolean; install: boolean; restart: boolean }

export function useEndingGuard(id: string, stop: () => void, restartNow: () => void, onCancel?: () => void): {
  stop: () => void
  restart: () => void
  dialog: ReactNode
} {
  const [ending, setEnding] = useState<Ending | null>(null)
  const guarded = useCallback((restart: boolean, run: () => void) => {
    const shell = shellRuns(id)
    const install = machineWorks(id)
    if (shell || install) setEnding({ shell, install, restart })
    else run()
  }, [id])
  const confirm = () => {
    const was = ending
    setEnding(null)
    if (was?.restart) restartNow()
    else stop()
  }
  const close = () => {
    setEnding(null)
  }
  const dialog = (
    <ConfirmDialog open={ending !== null} destructive
      title={ending?.restart ? t('Restart the machine?') : t('Stop the machine?')}
      action={ending?.restart ? t('Restart the machine') : t('Stop the machine')}
      onClose={close} onCancel={onCancel} onConfirm={confirm}>
      {ending?.shell && ending.install ? t('The shell in the terminal and the install that runs end with it.')
        : ending?.shell ? t('The shell in the terminal ends with it.')
          : t('The install that runs ends with it.')}
    </ConfirmDialog>
  )
  return {
    stop: useCallback(() => guarded(false, stop), [guarded, stop]),
    restart: useCallback(() => guarded(true, restartNow), [guarded, restartNow]),
    dialog,
  }
}
