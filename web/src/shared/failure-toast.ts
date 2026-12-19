/* A failed command told with a toast. One that needs a (new) guest image offers
   setup in Settings → Machines & Storage; a locked secret store, «Unlock»; one
   nobody can act on offers its detail to copy, as `showError` does. */
import { errorDetail, errorKind } from './api'
import { t } from './i18n'
import { requestSpotlight } from './lib/spotlight'
import { storeAction } from './secret-unlock'
import { serverPartSkewAction } from './server-update-nav'
import { showToast } from './ui/toast'

/** `retry`: runs what failed again (offered for a secret store's failure). */
export function showFailure(title: string, error: unknown, retry?: () => void) {
  const detail = errorDetail(error)
  const action = errorKind(error) === 'noImage'
    ? { label: t('Finish setup'), onClick: () => { requestSpotlight('settings:guest-image'); window.location.hash = '#settings/machines' } }
    : serverPartSkewAction(error) ?? storeAction(error, retry) ?? (detail === null
      ? undefined
      : { label: t('Copy details'), onClick: () => { void navigator.clipboard.writeText(detail) } })
  showToast(title, 'error', action)
}
