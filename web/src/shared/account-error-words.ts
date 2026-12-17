/* Why a harness's several accounts could not change (ADR 0037;
   `apps/desktop/src/accounts.rs` `command_error`). */
import { t } from '~/shared/i18n'

export function accountsErrorWords(p: Record<string, string>): string {
  switch (p.why) {
    case 'inUse': return t('{harness} is running in the machine: close its sessions first, or it could write its sign-in back.', p)
    case 'notOffered': return t('{harness} cannot keep several accounts in one profile.', p)
    case 'ownFolder': return t('{harness}\'s folder is set by this profile\'s variables or the machine\'s shell settings: another account would not be used.', p)
    case 'usesKey': return t('{harness} uses an API key in this profile: switch it to its account first.', p)
    case 'full': return t('An agent has at most 3 accounts in a profile.')
    case 'nameTaken': return t('Another account of this agent has that name.')
    case 'name': return t('An account\'s name is one line of up to 40 characters.')
    case 'noSuchSlot': return t('This account is no longer there.')
    default: return t('The accounts of this agent could not change.')
  }
}
