/* Words of the profile top bar (`ProfileTopBar`). */
import type { ExitAddress } from '~/shared/api'
import { t } from '~/shared/i18n'
import { exitLabel } from '~/shared/profile-words'

import type { TopBarProfile } from './ProfileTopBarActions'

/** The exit in the top bar: the country's short code while the machine runs
 *  and its exit is known («US»), otherwise the exit's kind. No emoji. */
export function compactExitLabel(
  profile: Pick<TopBarProfile, 'exit' | 'runtimeMode' | 'serverName'>,
  addr: ExitAddress | null,
  running: boolean,
): string {
  const short = running && addr?.country ? addr.country.toUpperCase() : null
  if (profile.runtimeMode === 'direct_host') return short ?? profile.serverName ?? t('Direct VPS')
  if (profile.exit === 'none') return exitLabel('none')
  return short ?? exitLabel(profile.exit)
}
