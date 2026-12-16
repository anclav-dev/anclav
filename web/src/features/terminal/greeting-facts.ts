/* What the greeting says of a profile, gathered from what the app already
   knows (its record, the use the core measured, the harnesses it installed,
   the exit address found as the machine started): nothing is asked of the
   machine. A fact that cannot be read is left out. Nothing secret is read:
   no key, no address of the machine, no proxy login. Worded in English
   whatever the interface language is: the greeting is the terminal's own. */
import { api, type ExitKind } from '~/shared/api'
import { inEnglish } from '~/shared/i18n'
import { countryName, hardwareLine, uptimeWords } from '~/shared/profile-words'

import { greeting, type GreetingFacts } from './greeting'
import { maskedAddress } from './mask-address'
import { loadTerminalSettings } from './settings'
import { themeColours } from './themes'

const SEP = ' · '

/** The exits' names: plain English, not the interface's (those are made when the
 *  page loads, in its language). */
const EXIT_NAME: Record<ExitKind, string> = {
  none: 'Offline',
  system: 'This computer',
  http: 'HTTP proxy',
  socks5: 'SOCKS5 proxy',
  ssh: 'SSH Proxy',
  wireguard: 'WireGuard',
  tor: 'Tor',
}

type Answers = {
  profile: PromiseSettledResult<Awaited<ReturnType<typeof api.getProfile>>>
  harnesses: PromiseSettledResult<Awaited<ReturnType<typeof api.harnesses>>>
  usage: PromiseSettledResult<Awaited<ReturnType<typeof api.usage>>>
  address: PromiseSettledResult<Awaited<ReturnType<typeof api.exitAddress>>>
}

/** Runnable CLI command for an installed harness: the executable name from its
 *  login command (e.g. `claude` from `claude auth login`), falling back to id. */
export function harnessCommand(h: { id: string; login: string }): string {
  return h.login.trim().split(/\s+/)[0] || h.id
}

function worded(profileId: string, { profile, harnesses, usage, address }: Answers): GreetingFacts {
  const out: GreetingFacts = { profile: profileId }
  if (profile.status === 'fulfilled') {
    const p = profile.value
    out.profile = p.name
    out.device = `${p.device.user}@${p.device.hostname}`
    out.hardware = hardwareLine(p.hardware)
    const where = address.status === 'fulfilled' && address.value?.ip
      ? [maskedAddress(address.value.ip), address.value.country ? countryName(address.value.country) : ''] : []
    out.exit = [EXIT_NAME[p.exit], ...where].filter(Boolean).join(SEP)
  }
  if (harnesses.status === 'fulfilled') {
    const installed = harnesses.value.harnesses.filter(h => h.installed !== null)
    out.harnesses = installed.map(h => h.title)
    out.commands = Array.from(new Set(installed.map(harnessCommand).filter(Boolean)))
  }
  const up = usage.status === 'fulfilled' ? usage.value.machines[profileId]?.up : undefined
  if (up !== undefined) out.uptime = uptimeWords(up)
  return out
}

async function facts(profileId: string): Promise<GreetingFacts> {
  const [profile, harnesses, usage, address] = await Promise.allSettled([
    api.getProfile(profileId), api.harnesses(profileId), api.usage(), api.exitAddress(profileId, false),
  ])
  return inEnglish(() => worded(profileId, { profile, harnesses, usage, address }))
}

/** Gives the core the greeting for the profile's next new shell (in `slot`,
 *  its first when none), as the setting says (a shell that runs already shows
 *  none). It draws it as the screen's first output, before the shell's own. A
 *  greeting that cannot be made is no reason for the shell not to open. */
export async function keepGreeting(profileId: string, columns: number, slot?: number): Promise<void> {
  const settings = await loadTerminalSettings()
  if (!settings.greeting) return
  try {
    await api.terminalGreeting(profileId, greeting(await facts(profileId), columns, themeColours(settings.theme)), slot)
  } catch { /* the shell opens without it */ }
}
