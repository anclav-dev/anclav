/* How a project's row reads (docs/DESIGN.md §13): the dot's tone and one summary
   line, state first — «Synced · ~/work/app · 1,234 files», «Syncing 12 · …»,
   «2 conflicts · …», «Failed · <reason>». */
import type { ProjectView } from '~/shared/api'
import { CoreError } from '~/shared/core-errors'
import { num, t, tn } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'

/** A folder's own name: the last part of its path in the machine. */
export function folderName(path: string): string {
  return path.slice(path.lastIndexOf('/') + 1)
}

/** The folder in the machine as the person types it. */
export function guestShort(p: ProjectView): string {
  return `~/work/${p.name}`
}

/** A project saved from the machine whose first copy still runs. */
function copyingNow(p: ProjectView, firstCopy: boolean): boolean {
  return firstCopy && (p.state === 'starting' || p.state === 'syncing')
}

/** Green while it syncs (or its first copy runs), yellow while it starts or
 *  has conflicts or files to look at, red when it failed, grey while the
 *  machine is stopped. */
export function projectTone(p: ProjectView, firstCopy = false): DotTone {
  if (p.state === 'off') return 'off'
  if (p.state === 'error') return 'broken'
  if (copyingNow(p, firstCopy)) return 'ok'
  if (p.state === 'starting' || p.conflictCount > 0 || p.toReviewCount > 0) return 'attention'
  return 'ok'
}

/** The project waits for the person: an error, a conflict, a change to review. */
export function needsAttention(p: ProjectView): boolean {
  return p.state === 'error' || p.conflictCount > 0 || p.toReviewCount > 0
}

/** What the project's dot means. */
export function projectToneHint(tone: DotTone): string {
  switch (tone) {
    case 'off': return t('The machine is off: nothing syncs now')
    case 'broken': return t('Syncing stopped with an error: open it to see why')
    case 'attention': return t('Starting, or a change waits for your review')
    default: return t('In step with this computer')
  }
}

export function conflictsWord(n: number): string {
  return tn(n, { one: '{n} conflict', other: '{n} conflicts' })
}

function lead(p: ProjectView): string {
  switch (p.state) {
    case 'off': return t('Not syncing')
    case 'starting': return t('Starting')
    case 'error': return t('Failed')
    case 'syncing': return t('Syncing {n}', { n: num(p.pending, 0) })
    case 'synced': return p.conflictCount > 0 ? conflictsWord(p.conflictCount) : t('Synced')
  }
}

export function projectSummary(p: ProjectView, firstCopy = false): string {
  if (p.state === 'error') return [lead(p), p.error ? new CoreError(p.error).message : ''].filter(Boolean).join(' · ')
  if (copyingNow(p, firstCopy)) return [t('Copying to this computer…'), guestShort(p)].join(' · ')
  const facts = [lead(p), guestShort(p)]
  if (p.state === 'syncing' && p.conflictCount > 0) facts.push(conflictsWord(p.conflictCount))
  if (p.state === 'synced' || p.state === 'syncing') {
    facts.push(tn(p.files, { one: '{n} file', other: '{n} files' }))
  }
  if (p.state !== 'off' && p.toReviewCount > 0) {
    facts.push(tn(p.toReviewCount, { one: '{n} to review', other: '{n} to review' }))
  }
  if (p.state !== 'off' && p.heldBackCount > 0) {
    facts.push(tn(p.heldBackCount, { one: '{n} held back', other: '{n} held back' }))
  }
  if (p.state !== 'off' && p.notSynced > 0) {
    facts.push(tn(p.notSynced, { one: '{n} not synced', other: '{n} not synced' }))
  }
  return facts.join(' · ')
}

/** Ignore patterns as typed in «Also skip»: split on commas and spaces. */
export function splitPatterns(text: string): string[] {
  return text.split(/[\s,]+/).filter(Boolean)
}

/** The guest folder's `cd`, typed into the profile's terminal. Names are plain
 *  (letters, digits, `._-`), so nothing needs quoting. */
export function cdLine(p: ProjectView): string {
  return `cd ${guestShort(p)}\r`
}
