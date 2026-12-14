/* Reaching a running machine from outside the app: the ssh command for any
   terminal, and the same command opened in the system's Terminal. */
import { keepGreeting } from '~/features/terminal'
import { api } from '~/shared/api'
import { t } from '~/shared/i18n'
import { clipboard } from '~/shared/ui/context-menu'
import { showToast } from '~/shared/ui/toast'
import { showError } from '~/shared/ui/error-toast'

export async function copySshCommand(id: string) {
  try {
    await clipboard.write(await api.sshCommand(id))
    showToast(t('The ssh command is copied'))
  } catch (e) {
    showError(e)
  }
}

/** The width the system's Terminal opens at. */
const OUTSIDE_COLUMNS = 80

/** Opens the system's Terminal on the profile; its greeting (as the setting
 *  says) is made here and printed there before ssh. */
export function openInTerminal(id: string) {
  keepGreeting(id, OUTSIDE_COLUMNS)
    .then(() => api.openInTerminal(id))
    .catch((e: unknown) => showError(e))
}
