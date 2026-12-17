/* The words a profile's state, exit and machine are shown with, in one place. */
import type { ExitKind, Finding, Hardware, HostValueKind, ProfileState, StopReason, Use } from './api-types'
import { locale, num, t, tn } from './i18n'
import { memoryText } from './format'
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

/** Automatic stop metadata carried by `ProfileSummary` / `ProfileDetail`. */
export type StopMeta = {
  stoppedIdle?: boolean
  stopReason?: StopReason
  stopBatteryPercent?: number
}

/** Resolves the active automatic stop reason from either a boolean or profile metadata. */
export function effectiveStopReason(meta?: boolean | StopMeta): StopReason | undefined {
  if (typeof meta === 'boolean') return meta ? 'idle' : undefined
  if (!meta) return undefined
  return meta.stopReason ?? (meta.stoppedIdle ? 'idle' : undefined)
}

/** Notice text for a machine stopped automatically (idle or low battery). */
export function autoStopNoticeText(reason: StopReason, batteryPercent?: number): string {
  if (reason === 'lowBattery') {
    return batteryPercent !== undefined
      ? t('Stopped due to low battery ({percent}%)', { percent: batteryPercent })
      : t('Stopped due to low battery')
  }
  return t('Stopped due to inactivity')
}

/** The state's word; a machine that stopped automatically or with an error says why. */
export function stateWord(shown: ProfileState, meta?: boolean | StopMeta): string {
  if (shown === 'failed') return t('Stopped with an error')
  if (shown === 'stopped') {
    const reason = effectiveStopReason(meta)
    if (reason === 'idle') return t('Stopped due to inactivity')
    if (reason === 'lowBattery') return t('Stopped due to low battery')
  }
  return stateLabel(shown)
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

/** What the state's dot means (its hover hint), with what to do when it
 *  needs attention. */
export function stateHint(
  shown: ProfileState,
  exitDown?: string,
  imageOlder?: boolean,
  meta?: boolean | StopMeta,
): string {
  switch (shown) {
    case 'running':
      if (exitDown) return t('Running, but its network exit is down: no internet now')
      return imageOlder ? t('Running an older system; a restart updates it') : t('The machine is on')
    case 'starting': return t('The machine is starting up')
    case 'stopping': return t('The machine is shutting down')
    case 'stopped': {
      const reason = effectiveStopReason(meta)
      if (reason === 'idle') return t('Stopped due to inactivity; its disk and files are kept')
      if (reason === 'lowBattery') {
        const pct = typeof meta === 'object' ? meta.stopBatteryPercent : undefined
        return pct !== undefined
          ? t('Stopped due to low battery ({percent}%); its disk and files are kept', { percent: pct })
          : t('Stopped due to low battery; its disk and files are kept')
      }
      return t('The machine is off; its disk and files are kept')
    }
    case 'failed': return t('The machine stopped with an error: open the profile to see why')
  }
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

/** What choosing an exit means for the person (a hover hint in the list). */
export function exitTip(kind: ExitKind): string {
  switch (kind) {
    case 'none': return t('No internet at all inside the machine')
    case 'system': return t('Goes out like your own computer: sites see your address')
    case 'http': return t('Goes out through an HTTP proxy server you have')
    case 'socks5': return t('Goes out through a SOCKS5 proxy server you have')
    case 'ssh': return t('Goes out through your own server, over SSH')
    case 'wireguard': return t('Goes out through a WireGuard VPN, from its config file')
    case 'tor': return t('Hides where you are; slower, and some sites block it')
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

/** Memory and CPU now: «444 MB · CPU 0.1 %». */
export function usageWords(u: Use): string {
  const memory = memoryText(u.memory)
  return u.cpu === undefined ? memory : t('{memory} · CPU {cpu} %', { memory, cpu: num(u.cpu) })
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
    case 'appImageShared': return t('Move the anclav AppImage to a folder of your own before connecting other apps.')
    case 'appImageMissing': return t('Start anclav from its AppImage file before connecting other apps.')
    case 'cliLauncherNotWritten': return t('anclav could not write its launcher in its data folder. Make sure the folder can be written, then restart anclav.')
    case 'launchFailed': return t('Could not open {name}.', p)
    default: return t('Could not open the external app.')
  }
}
