/* A failed command as a pop-up message: the sentence for the person and, when
   nobody can act on it (`internal`, `failed`: the words are calm, the cause is
   not in them), «Copy details» with the cause. The cause is in the app's log
   too (`app.log` in the data folder, written by `shared/api.ts`). */
import { errorDetail, errorMessage } from '~/shared/api'
import { noImageAction } from '~/shared/failure-toast'
import { t } from '~/shared/i18n'
import { storeAction } from '~/shared/secret-unlock'
import { serverPartSkewAction } from '~/shared/server-update-nav'

import { clipboard } from './context-menu'
import { showToast } from './toast'

/** `retry`: runs what failed again (offered for a secret store's failure). */
export function showError(error: unknown, retry?: () => void) {
  const detail = errorDetail(error)
  const copy = noImageAction(error)
    ?? serverPartSkewAction(error)
    ?? storeAction(error, retry)
    ?? (detail === null
      ? undefined
      : { label: t('Copy details'), onClick: () => { void clipboard.write(detail).catch(() => {}) } })
  showToast(errorMessage(error), 'error', copy)
}
