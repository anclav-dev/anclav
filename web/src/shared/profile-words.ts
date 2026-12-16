/* The words a profile's state, exit and machine are shown with, in one place. */
import type { ExitKind, Finding, Hardware, HostValueKind, ProfileState, Use } from './api-types'
import { locale, num, t, tn } from './i18n'
import { sizeWords } from './size-words'
import type { DotTone } from './ui/dot'

export function stateLabel(shown: ProfileState): string {
  switch (shown) {
    case 'stopped': return t('Stopped')
    case 'starting': return t('Starting')
    case 'stopping': return t('Stopping')
    case 'running': return t('Running')
    case 'failed': return t('Failed')
  }
}

export const STATE_WORD: Record<ProfileState, string> = {
  get stopped() { return stateLabel('stopped') },
  get starting() { return stateLabel('starting') },
  get stopping() { return stateLabel('stopping') },
  get running() { return stateLabel('running') },
  get failed() { return stateLabel('failed') },
}

/** The state's word; a machine that stopped itself while unused says so. */
export function stateWord(shown: ProfileState, stoppedIdle?: boolean): string {
  return shown === 'stopped' && stoppedIdle ? t('Stopped while unused') : stateLabel(shown)
}

export const STATE_TONE: Record<ProfileState, DotTone> = {
  stopped: 'off',
  starting: 'attention',
  stopping: 'attention',
  running: 'ok',
  failed: 'broken',
}

/** The state's dot; a running machine whose exit does not work, or that runs
 *  an older image than the current one, needs attention. */
export function stateTone(shown: ProfileState, exitDown?: string, imageOlder?: boolean): DotTone {
  return shown === 'running' && (exitDown || imageOlder) ? 'attention' : STATE_TONE[shown]
}

/** The exits in the order they are offered. */
export const EXIT_KINDS: readonly ExitKind[] = ['none', 'tor', 'socks5', 'http', 'ssh', 'wireguard', 'system']

/** Localized label for a network exit kind, resolved dynamically at render time. */
export function exitLabel(kind: ExitKind): string {
  switch (kind) {
    case 'none': return t('Offline')
    case 'system': return t('This computer')
    case 'http': return t('HTTP proxy')
    case 'socks5': return t('SOCKS5 proxy')
    case 'ssh': return t('SSH Proxy')
    case 'wireguard': return t('WireGuard')
    case 'tor': return t('Tor')
  }
}

export const EXIT_WORD: Record<ExitKind, string> = {
  get none() { return exitLabel('none') },
  get system() { return exitLabel('system') },
  get http() { return exitLabel('http') },
  get socks5() { return exitLabel('socks5') },
  get ssh() { return exitLabel('ssh') },
  get wireguard() { return exitLabel('wireguard') },
  get tor() { return exitLabel('tor') },
}

/** «Neoverse-N1 · 4 cores · 4 GB». */
export function hardwareLine(h: Hardware): string {
  return [h.cpu || t('Own CPU'), tn(h.cores, { one: '{n} core', other: '{n} cores' }), sizeWords(h.memoryMib)]
    .join(' · ')
}

/** «4 GB», «1.5 GB» in the interface language. */
export function gb(n: number): string {
  return t('{n} GB', { n: num(n) })
}

const BYTES_PER_MB = 1_000_000
const BYTES_PER_GB = 1_000_000_000
const MB_PER_GB = 1000

/** Memory and CPU now: «444 MB · CPU 0.1 %». */
export function usageWords(u: Use): string {
  const memory = bytesWord(u.memory)
  return u.cpu === undefined ? memory : t('{memory} · CPU {cpu} %', { memory, cpu: num(u.cpu) })
}

/** A size on the disk or in memory, as the system's own tools count it
 *  (decimal units): «840 MB», «1.5 GB». Switches to GB once rounded MB would
 *  otherwise print «1,000 MB». */
export function bytesWord(bytes: number): string {
  return Math.round(bytes / BYTES_PER_MB) < MB_PER_GB
    ? t('{n} MB', { n: num(bytes / BYTES_PER_MB, 0) })
    : gb(Math.round(bytes / BYTES_PER_GB * 10) / 10)
}

function hostValueLabel(what: HostValueKind): string {
  switch (what) {
    case 'name': return t("this computer's name")
    case 'user': return t("this computer's user")
    case 'home': return t("this computer's home folder")
    case 'cpu': return t("this computer's CPU")
    case 'maker': return t('the maker of this computer')
    case 'hypervisor': return t('the VM library')
    case 'serial': return t("this computer's serial number")
    case 'dnsServer': return t("this computer's DNS server")
    case 'gateway': return t("this computer's router")
    case 'mac': return t("this computer's MAC address")
    case 'ip': return t("this computer's IP address")
  }
}

/** One finding of the privacy check, as a sentence. */
export function findingText(f: Finding): string {
  const seen = (v: string | null) => v ?? t('nothing')
  switch (f.kind) {
    case 'hostValue': return t('{what} ({value}) appears in the machine', { what: hostValueLabel(f.what), value: f.value })
    case 'hostDiskSize': return t("The machine's disk has the size of this computer's disk")
    case 'hostFolder': return t('A folder of this computer is mounted in the machine')
    case 'cpuModel': return t('The machine names its CPU {seen}, the profile says {profile}', { seen: seen(f.seen), profile: f.profile })
    case 'midr': return t('The CPU reports Hardware ID {seen}, the profile says {profile}', { seen: seen(f.seen), profile: f.profile })
    case 'cpuFeatures': return t("The CPU's features are not {model}'s: {seen}", { model: f.model, seen: seen(f.seen) })
    case 'ipv6': return t('IPv6 is on in the machine')
    case 'dmi': return t('The machine exposes firmware Hardware IDs: {text}', { text: f.text })
  }
}

export function formatBytes(n: number): string {
  if (n < 1024) return t('{n} B', { n })
  if (n < 1024 ** 2) return t('{n} KB', { n: num(n / 1024, 0) })
  if (n < 1024 ** 3) return t('{n} MB', { n: num(n / 1024 ** 2) })
  return t('{n} GB', { n: num(n / 1024 ** 3) })
}

const MINUTE_S = 60
const HOUR_M = 60
const DAY_M = 24 * HOUR_M

/** How long the machine has run: «3 d 4 h», «2 h 5 min», «5 min». */
export function uptimeWords(seconds: number): string {
  const minutes = Math.floor(Math.max(0, seconds) / MINUTE_S)
  if (minutes < 1) return t('under a minute')
  const days = Math.floor(minutes / DAY_M)
  const hours = Math.floor((minutes % DAY_M) / HOUR_M)
  if (days > 0) return t('{d} d {h} h', { d: days, h: hours })
  if (hours > 0) return t('{h} h {m} min', { h: hours, m: minutes % HOUR_M })
  return t('{m} min', { m: minutes })
}

/** A country's name in the interface language, from its two letters. */
export function countryName(code: string): string {
  try {
    return new Intl.DisplayNames([locale()], { type: 'region' }).of(code) ?? code
  } catch {
    return code
  }
}

/** A country's flag emoji from its two-letter ISO 3166 code. */
export function countryFlag(code: string | undefined): string | null {
  if (!code || !/^[A-Z]{2}$/.test(code)) return null
  return String.fromCodePoint(...[...code].map(c => 0x1f1e6 + c.charCodeAt(0) - 65))
}

const HOUR_S = 60 * MINUTE_S
const DAY_S = 24 * HOUR_S

/** How long ago `at` was (seconds since the Unix epoch), from `now`: «just
 *  now», «5 min ago», «2 h ago», «3 d ago». */
export function agoWords(at: number, now = Date.now() / 1000): string {
  const s = Math.max(0, now - at)
  if (s < MINUTE_S) return t('just now')
  if (s < HOUR_S) return t('{n} min ago', { n: Math.floor(s / MINUTE_S) })
  if (s < DAY_S) return t('{n} h ago', { n: Math.floor(s / HOUR_S) })
  return t('{n} d ago', { n: Math.floor(s / DAY_S) })
}

/** Profile notes and tags validation errors (`error_codes_domain.rs`). */
export function profileMetaErrorWords(p: Record<string, string>): string {
  switch (p.why ?? '') {
    case 'notesTooLong': return t('Notes are at most {max} characters.', p)
    case 'tooManyTags': return t('A profile can have at most {max} tags.', p)
    case 'tagEmpty': return t('A tag cannot be empty.')
    case 'tagTooLong': return t('A tag is at most {max} characters.', p)
    case 'tagInvalid': return t('Tags cannot contain commas or control characters.')
    default: return t('Something went wrong inside the app.')
  }
}

/** External editor or AI manager connection errors (`external_apps.rs`). */
export function externalAppErrorWords(p: Record<string, string>): string {
  switch (p.why ?? '') {
    case 'unknown': return t('This external app is not supported.')
    case 'notInstalled': return t('{name} is not installed on this computer.', p)
    case 'invalidPath': return t('The folder path inside the machine is not valid.')
    case 'appTranslocated': return t('Move anclav.app to Applications before connecting external apps over SSH.')
    case 'launchFailed': return t('Could not open {name}.', p)
    default: return t('Could not open the external app.')
  }
}
