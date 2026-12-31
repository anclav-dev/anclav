/* User-facing wording for local disk snapshot errors (`apps/desktop/src/snapshots.rs`). */
import { t } from './i18n'

export function snapshotErrorWords(
  code: 'snapshotNotFound' | 'snapshot',
  p: Record<string, string>,
): string {
  if (code === 'snapshotNotFound') return t('This snapshot is not there any more.')
  switch (p.why ?? '') {
    case 'invalidId': return t('This snapshot identifier is not valid.')
    case 'emptyName': return t('Give the snapshot a label or leave it blank.')
    case 'nameTooLong': return t('A snapshot label is at most {max} characters.', p)
    case 'controlChars': return t('A snapshot label cannot hold control characters.')
    case 'tooMany': return t('A profile can keep at most {max} snapshots.', p)
    case 'invalidDiskSize': return t('The disk image is empty or its size differs from the snapshot record.')
    case 'backupRequired': return t('Back up the current disk before restoring this older snapshot.')
    case 'restoreAfterBackup': return t('Restore did not finish. You can find backup {id} in the snapshot list.', p)
    case 'noDisk': return t('Start the machine once to initialize its disk before creating a snapshot.')
    case 'encryptionMismatch': return t('This snapshot does not match the profile’s current encryption setting.')
    case 'containerMounted': return t('The encrypted container is still mounted. Stop the machine and try again.')
    case 'localOnly': return t('Snapshots are only available for local profiles.')
    default: return t('Something went wrong inside the app.')
  }
}
