/* Encrypted `.anclav` profile bundle error wording (`core-errors.ts`). */
import { t } from './i18n'

export function bundleErrorWords(why: string, p: Record<string, string>): string {
  switch (why) {
    case 'passphraseTooShort': return t('Passphrase must be at least {min} characters.', p)
    case 'passphraseTooLong': return t('Passphrase is too long.')
    case 'invalidFormat': return t('This file is not a valid anclav profile package.')
    case 'unsupportedVersion': return t('This profile package was created by a newer version of anclav.')
    case 'invalidPassphraseOrCorrupt': return t('Wrong passphrase or damaged profile package.')
    case 'insufficientDiskSpace': return t('Not enough free space to import the machine disk. Free up space and try again.')
    case 'largeDiskConfirmationRequired': return t('The disk is larger than expected. Reopen the package and check its capacity.')
    case 'tooLarge': return t('This profile package exceeds the allowed size limit.')
    case 'symlinkRefused': return t('Symbolic links cannot be used for profile packages.')
    case 'serverDiskUnsupported': return t('Machine disk export is only available for profiles on this computer.')
    case 'encryptedDiskUnsupported': return t('Machine disk export is not supported for encrypted profiles.')
    case 'chooseFileAgain': return t('Choose the profile package file again.')
    default: return t('Something went wrong inside the app.')
  }
}
