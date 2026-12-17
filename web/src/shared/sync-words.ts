/* Why a project's sync waits (`syncRefused`, its folder on this computer), and
   why a folder cannot hold a project, in words. */
import { t, tn } from './i18n'

export function syncRefusedWords(p: Record<string, string>): string {
  const machine = p.side === 'machine'
  switch (p.why) {
    case 'diskFull': return machine
      ? t('«{path}» could not be synced: the machine’s disk is full. It is tried again later.', p)
      : t('«{path}» could not be synced: this computer’s disk is full. It is tried again later.', p)
    case 'nameTooLong': return machine
      ? t('«{path}» could not be synced: its name is too long for the machine. Rename it on this computer.', p)
      : t('«{path}» could not be synced: its name is too long for this computer. Rename it in the machine.', p)
    case 'notWritable': return machine
      ? t('«{path}» could not be synced: the machine may not write there.', p)
      : t('«{path}» could not be synced: this computer does not allow writing there.', p)
    case 'recoveryFull': return t('«{path}» was not deleted or replaced on this computer: the copies kept of what the machine changed in the last day are full. Look at them in the project’s recovery folder.', p)
    case 'tooLargeToKeep': return t('«{path}» was not deleted or replaced on this computer: it is larger than the copies kept of what the machine changes may be, so it could not be kept. If that is what you meant, delete or replace it on this computer yourself.', p)
    default: return t('«{path}» could not be synced; it is tried again later.', p)
  }
}

/** The project folder on this computer is not there (`projectFolderGone`),
    another folder is in its place (`projectFolderReplaced`), or many of its files
    went at once and the other side waits (`massDeletion`), or git objects wait
    for what replaces them (`gitObjectsWaiting`). */
export function projectFolderWords(code: 'projectFolderGone' | 'projectFolderReplaced' | 'massDeletion' | 'gitObjectsWaiting', p: Record<string, string>): string {
  if (code === 'gitObjectsWaiting') {
    return p.side === 'machine'
      ? t('«{path}» from this computer is not in the machine yet, so the git objects it replaces are kept there until it is.', p)
      : t('«{path}» from the machine is not on this computer yet, so the git objects it replaces are kept here until it is.', p)
  }
  if (code === 'massDeletion') {
    const n = Number(p.count ?? 0)
    return p.side === 'machine'
      ? tn(n, { one: '{n} file deleted on this computer is not deleted in the machine yet: so much at once may be a folder not fully there. If it stays deleted for 10 minutes, the machine follows.', other: '{n} files deleted on this computer are not deleted in the machine yet: so many at once may be a folder not fully there. If they stay deleted for 10 minutes, the machine follows.' })
      : tn(n, { one: '{n} file the machine deleted is not deleted on this computer yet: so much at once may be a project being cloned again. If it stays deleted for 10 minutes, this computer follows, keeping a copy in the project’s recovery folder.', other: '{n} files the machine deleted are not deleted on this computer yet: so many at once may be a project being cloned again. If they stay deleted for 10 minutes, this computer follows, keeping copies in the project’s recovery folder.' })
  }
  return code === 'projectFolderGone'
    ? t('The project folder on this computer is missing or empty: nothing is synced, and nothing in the machine is deleted, until it is back.')
    : t('Another folder, without most of the project’s files, is where the project folder was on this computer: nothing is synced, and nothing in the machine is deleted, until the project folder is back.')
}

/** A folder on this computer that cannot hold a project. */
export function projectPlaceWords(code: 'projectHome' | 'projectOwnData' | 'projectKeys' | 'projectFolderUsed', p: Record<string, string>): string {
  switch (code) {
    case 'projectHome': return t('{folder} holds your whole home folder: choose a folder inside it.', p)
    case 'projectOwnData': return t('A project cannot be inside anclav’s own data or hold it.')
    case 'projectKeys': return t('{folder} holds keys or the system’s data: choose another folder.', p)
    case 'projectFolderUsed': return t('{folder} holds files already: choose another place.', p)
  }
}
