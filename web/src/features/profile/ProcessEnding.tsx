/* The questions before a process is ended (`useEnding`): «End …?», and
   «… is still running» when it stayed after it was asked. */
import { t } from '~/shared/i18n'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { VisibleText } from '~/shared/ui/visible-text'

import type { Endings } from './useEnding'

export function EndingDialogs({ endings: { ending, kill, close } }: { endings: Endings }) {
  return (
    <>
      <ConfirmDialog open={ending?.stage === 'ask'} destructive
        title={<VisibleText text={t('End «{name}»?', { name: ending?.row.name ?? '' })} />}
        action={t('End process')} onClose={close} onConfirm={() => { if (ending) kill(ending.row, false) }}>
        {t('The process is asked to end and can save its work first.')}
      </ConfirmDialog>
      <ConfirmDialog open={ending?.stage === 'stuck'} destructive cancel={t('Wait')}
        title={<VisibleText text={t('«{name}» is still running', { name: ending?.row.name ?? '' })} />}
        action={t('End at once')} onClose={close} onConfirm={() => { if (ending) kill(ending.row, true) }}>
        {t('It did not end when asked. Ended at once, it loses what it has not saved.')}
      </ConfirmDialog>
    </>
  )
}
