/* The profile's Overview, one summary line per row, its values joined with
   « · » and each named: «Running · CPU 0.2 % · RAM 485 MB · Disk 1.2 GB · up
   2 h 5 min». Pure rules, no React. */
import type { BlockedCount, ExitAddress, ProjectView, Use } from '~/shared/api'
import { num, t, tn } from '~/shared/i18n'
import { whyWords } from '~/shared/network-words'
import { bytesWord, countryName, uptimeWords } from '~/shared/profile-words'

import { conflictsWord } from './project-words'

import { SEP } from '~/shared/ui/summary-row'

export { SEP }

/** What the machine takes of this computer, each number with its name: its CPU
 *  and memory and how long it has run (`use`, only while it runs), and its
 *  disk (`disk` in bytes, a stopped machine's too). */
export function machineFacts(use: Use | undefined, disk: number | null): string[] {
  const facts: string[] = []
  if (use?.cpu !== undefined) facts.push(t('CPU {n} %', { n: num(use.cpu) }))
  if (use) facts.push(t('RAM {size}', { size: bytesWord(use.memory) }))
  if (disk !== null) facts.push(t('Disk {size}', { size: bytesWord(disk) }))
  if (use?.up !== undefined) facts.push(t('up {time}', { time: uptimeWords(use.up) }))
  return facts
}

/** The country's flag as emoji (the regional-indicator letters of its two
 *  letters; the system draws them, nothing is bundled); none for anything else. */
export function flagOf(code: string | undefined): string | null {
  if (!code || !/^[A-Za-z]{2}$/.test(code)) return null
  const first = 0x1f1e6 - 'A'.charCodeAt(0)
  return String.fromCodePoint(...[...code.toUpperCase()].map(c => first + c.charCodeAt(0)))
}

/** The exit address as the row says it: the country's name (or why the address
 *  is not known) and, apart, the address itself, which the row hides. */
export function addressWords(a: ExitAddress): { summary: string; ip?: string } {
  if (a.ip) return { summary: a.country ? countryName(a.country) : '', ip: a.ip }
  const why = whyWords(a.why ?? '')
  return { summary: why ? [t('Not found'), why].join(SEP) : t('Not found') }
}

/** «Blocked today: 37 requests of telemetry and trackers · most: Claude Code». */
export function blockedWords(b: BlockedCount): string {
  if (b.count === 0) return t('Nothing blocked today')
  const count = tn(b.count, {
    one: 'Blocked today: {n} request of telemetry and trackers',
    other: 'Blocked today: {n} requests of telemetry and trackers',
  })
  return b.most ? [count, t('most: {what}', { what: b.most })].join(SEP) : count
}

/** «Installed 2 · signed in: Claude Code, Codex». */
export function providersWords(installed: number, signedIn: string[]): string {
  if (installed === 0) return t('None installed')
  const facts = [tn(installed, { one: 'Installed {n}', other: 'Installed {n}' })]
  if (signedIn.length > 0) facts.push(t('signed in: {names}', { names: signedIn.join(', ') }))
  return facts.join(SEP)
}

/** What of the projects needs a look first, then how many there are. */
export function projectsWords(projects: ProjectView[]): string {
  if (projects.length === 0) return t('No projects')
  const sum = (f: (p: ProjectView) => number) => projects.reduce((n, p) => n + f(p), 0)
  const live = projects.filter(p => p.state !== 'off')
  const failed = live.filter(p => p.state === 'error').length
  const review = sum(p => (p.state === 'off' ? 0 : p.toReviewCount))
  const conflicts = sum(p => (p.state === 'off' ? 0 : p.conflictCount))
  const lead = failed > 0 ? tn(failed, { one: '{n} failed', other: '{n} failed' })
    : review > 0 ? tn(review, { one: '{n} waits for review', other: '{n} wait for review' })
      : conflicts > 0 ? conflictsWord(conflicts)
        : live.length === 0 ? t('Not syncing')
          : live.some(p => p.state === 'syncing' || p.state === 'starting') ? t('Syncing')
            : t('All synced')
  return [lead, tn(projects.length, { one: '{n} project', other: '{n} projects' })].join(SEP)
}

/** The local midnight that starts today, in seconds since the Unix epoch. */
export function todayStart(now: Date): number {
  return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime() / 1000
}
