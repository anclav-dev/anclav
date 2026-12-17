/* Picking Tor as a profile's exit asks first: many services of AI agents
   block or flag sign-ins through Tor, and it is much slower. Shown only when
   a profile's exit is changed to Tor (a new profile or its «Network» page),
   never for a profile that already goes out through Tor, nor for a server's
   own connection. «Cancel» keeps the exit as it was. */
import { t } from './i18n'
import { ConfirmDialog } from './ui/confirm-dialog'

export function TorExitWarning({ open, onClose, onConfirm }: {
  open: boolean
  onClose: () => void
  onConfirm: () => void
}) {
  return (
    <ConfirmDialog open={open} discouraged title={t('Tor is not recommended for AI agents')}
      action={t('Choose Tor')} onClose={onClose} onConfirm={onConfirm}>
      {t('Many AI agent services block or flag sign-ins through Tor, and the account may be limited. Working through Tor is also much slower. For agents, a proxy or WireGuard is better.')}
    </ConfirmDialog>
  )
}
