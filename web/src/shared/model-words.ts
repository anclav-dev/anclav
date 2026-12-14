/* Why the core refused an endpoint or a secret variable (ADR 0016), from the
   `why` of its error. */
import { t } from './i18n'

export function endpointWords(why: string): string {
  switch (why) {
    case 'name': return t('A name is 1–32 lower-case letters, digits and «-», starting with a letter.')
    case 'reserved': return t('This name belongs to a provider or an AI agent: choose another.')
    case 'url': return t('The address must be https, without a login, query or fragment.')
    case 'local': return t('This address is on this computer or its network: choose that place.')
    case 'plain': return t('Plain http only to a server on this computer or in its network, with its port.')
    case 'place': return t('The address is not where the chosen place says.')
    case 'model': return t('A model id is letters, digits and «. _ : / @ + -».')
    case 'models': return t('Too many models for one endpoint.')
    case 'count': return t('Too many endpoints in this profile.')
    case 'taken': return t('The profile already has an endpoint with this name.')
    case 'port': return t('Another server of this computer or its network uses this port.')
    case 'notAnthropic': return t('Claude Code speaks only the Anthropic API.')
    case 'header': return t('A header name uses letters, digits and «-»; its value must be plain ASCII.')
    case 'headers': return t('Too many custom headers for one endpoint.')
    case 'list': return t('The endpoint answered with something that is not a model list.')
    default: return t('No such endpoint.')
  }
}

export function variableWords(why: string): string {
  switch (why) {
    case 'name': return t('A name is capital letters, digits and «_», starting with a letter.')
    case 'system': return t('This variable belongs to the system: choose another name.')
    case 'taken': return t('This variable is set by a provider’s or an endpoint’s key.')
    default: return t('A value is visible characters on one line, without spaces.')
  }
}
