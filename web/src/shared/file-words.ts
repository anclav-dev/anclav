/* Why the machine refused work on its files (ADR 0017), in words. */
import { t } from './i18n'

export function fileWords(why: string): string {
  switch (why) {
    case 'notFound': return t('It is not there any more.')
    case 'denied': return t('The machine’s user may not do that.')
    case 'exists': return t('Something of that name is there already.')
    case 'notAFolder': return t('That is not a folder.')
    case 'notAFile': return t('Only regular files can be opened or downloaded.')
    case 'tooLarge': return t('It is larger than a transfer may be.')
    case 'busy': return t('Too many transfers at once: wait for one to finish.')
    case 'noTransfer': return t('The transfer is over.')
    case 'olderImage': return t('The machine’s image is too old for that: update it.')
    default: return t('The machine could not do it.')
  }
}
