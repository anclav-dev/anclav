/* Remote server command errors (`apps/desktop/src/server_views.rs`) and safe
   server display helpers (never exposing raw IPs in headers or disk cards). */
import { t } from './i18n'

const IPV4_RE = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/
const IPV6_BODY_RE = /^[0-9a-fA-F:.]+$/

/** True when `value` looks like a raw IPv4 or IPv6 literal (with optional brackets / port). */
export function isRawIpAddress(value: string | null | undefined): boolean {
  const trimmed = value?.trim() ?? ''
  if (!trimmed) return false
  let host = trimmed
  if (host.startsWith('[')) {
    const close = host.indexOf(']')
    if (close < 2) return false
    host = host.slice(1, close)
  } else {
    const firstColon = host.indexOf(':')
    const lastColon = host.lastIndexOf(':')
    if (firstColon > 0 && firstColon === lastColon) {
      const port = host.slice(lastColon + 1)
      if (/^\d{1,5}$/.test(port)) host = host.slice(0, lastColon)
    }
  }
  const v4 = IPV4_RE.exec(host)
  if (v4) return v4.slice(1).every(octet => Number(octet) <= 255)
  const colons = host.split(':').length - 1
  return colons >= 2 && IPV6_BODY_RE.test(host)
}

/** Friendly server alias if non-empty and not a raw IP address, otherwise `null`. */
export function safeServerAlias(name: string | null | undefined): string | null {
  const trimmed = name?.trim() ?? ''
  if (!trimmed || isRawIpAddress(trimmed)) return null
  return trimmed
}

/** Friendly server alias or `fallback` when the server name is empty or a raw IP. */
export function serverDisplayName(name: string | null | undefined, fallback: string): string {
  return safeServerAlias(name) ?? fallback
}

export type ServerErrorCode =
  | 'onServer'
  | 'serverCpuIdentityUnsupported'
  | 'serverPartSkew'
  | 'serverNotFound'
  | 'serverUnusable'
  | 'serverInUse'
  | 'serverIsEntry'
  | 'exitKeyStaysHere'
  | 'serverProfileNotDeleted'
  | 'serverDirectHostLimit'
  | 'directHostUnsupported'
  | 'serverValue'
  | 'noServerPart'
  | 'serverPartFailed'
  | 'serverKeySetup'
  | 'directHostUser'
  | 'rootUser'
  | 'serverNeedsRoot'
  | 'serverIsVia'
  | 'serverSwapNoRoom'
  | 'sshExitRouted'

export function serverErrorWords(code: ServerErrorCode, p: Record<string, string>): string {
  switch (code) {
    case 'onServer': return t('This is not available on a server yet.')
    case 'serverCpuIdentityUnsupported': return t('«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).', p)
    case 'serverPartSkew': {
      const alias = safeServerAlias(p.name)
      if (p.newer === 'true') {
        return alias
          ? t('«{name}» has a newer server part ({installed}) than this app ({app}): update anclav.', { ...p, name: alias })
          : t('This server has a newer server part ({installed}) than this app ({app}): update anclav.', p)
      }
      return alias
        ? t('«{name}» has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.', { ...p, name: alias })
        : t('This server has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.', p)
    }
    case 'serverNotFound': return t('This server is not there any more.')
    case 'serverUnusable': return t('Machines cannot run on «{name}»: check the server first.', p)
    case 'serverInUse': return t('Profiles live on this server ({profiles}): delete them first.', p)
    case 'serverIsEntry': return p.default === 'true'
      ? t('This server is the default entry hop: choose another default entry first.')
      : t('Profiles use this server as their entry hop ({profiles}): choose another entry for them first.', p)
    case 'exitKeyStaysHere': return t('«{name}» cannot make a user for tunnels only (its login is neither root nor allowed sudo without a password), so it is an exit only for profiles on this computer.', p)
    case 'serverProfileNotDeleted': return t('Its server could not remove this profile. If the server is gone for good, «anclav rm {id} --forget-here» removes it from this computer only; what it kept on the server stays there.', p)
    case 'serverDirectHostLimit': return t('«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).', p)
    case 'directHostUnsupported': return t('{feature} is not available in Direct VPS mode.', p)
    case 'rootUser': return t('Only a Direct VPS profile runs as root; this profile runs in a machine of its own, so its user cannot be root.')
    case 'directHostUser': return t('«{name}» logs in as {user}, but a Direct VPS profile runs under a separate user. Create that user on the server, or pick another server.', p)
    case 'serverSwapNoRoom': return t('On «{name}», {inSwap} MB is in swap and only {free} MB of memory is free: turning swap off now could stop programs there. Stop something on the server first, then try again.', p)
    case 'sshExitRouted': return t('«{name}» is one of your servers and is reached only through its route: its key is not read from here.', p)
    case 'serverIsVia': return t('Other servers are reached through this one ({servers}): change how they connect first.', p)
    case 'serverNeedsRoot': return t('«{name}» logs in without administrator rights, so the app cannot change this. Run the command under «More» on the server yourself.', p)
    case 'serverValue': return serverWords(p.why ?? '')
    case 'noServerPart': return t('This build of anclav has no server part for {arch} servers.', p)
    case 'serverPartFailed': return serverPartFailedWords(p.step ?? '', p)
    case 'serverKeySetup': return keySetupWords(p.why ?? '', p)
  }
}

/** Which server value was refused (`server_views.rs` `server_why`). */
function serverWords(why: string): string {
  switch (why) {
    case 'id': return t('A server identifier must be 16 lowercase hexadecimal characters.')
    case 'host': return t('The host is a name or an address: letters, digits, «.», «-» or «:».')
    case 'user': return t('The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».')
    case 'name': return t('A server name is 1–40 characters.')
    case 'keyName': return t('Choose a key from the list.')
    case 'publicKey': return t('The SSH public key must be a single line starting with ssh-ed25519.')
    case 'port': return t('The port is a number from 1 to 65535.')
    case 'route': return t('A server is reached directly, through Tor, a proxy, a WireGuard tunnel, or another of your servers.')
    case 'via': return t('A server can go through another of your servers that is reached without a further server, and not through itself.')
    case 'wireguardMissing': return t('Choose the WireGuard configuration file again.')
    default: return t('Something went wrong inside the app.')
  }
}

/** Which step of installing or removing the server part failed (`server_views.rs`). */
function serverPartFailedWords(step: string, p: Record<string, string>): string {
  switch (step) {
    case 'checking': return t('Could not prepare «{name}» for the server part.', p)
    case 'uploading': return t('Could not upload the server part to «{name}».', p)
    case 'unpacking': return t('Could not unpack the server part on «{name}».', p)
    case 'installing': return t('Could not install the server part on «{name}».', p)
    case 'uninstalling': return t('Could not remove the server part from «{name}».', p)
    case 'creatingUser': return t('Could not create the anclav user on «{name}».', p)
    case 'addingKey': return t('Could not add the app’s key on «{name}».', p)
    case 'swapOff': return t('Could not turn swap off on «{name}».', p)
    default: return t('Could not install the server part on «{name}».', p)
  }
}

/** Why the app's key could not be added (`server_views.rs` `key_setup_error`). */
function keySetupWords(why: string, p: Record<string, string>): string {
  switch (why) {
    case 'wrongPassword': return t('The server did not accept this password.')
    case 'noPasswords': return t('«{name}» does not accept passwords. Add the app’s key to ~/.ssh/authorized_keys on the server yourself.', p)
    case 'hostKeyChanged': return t('«{name}» shows a different identity than at the first connection, so the app does not log in. If the server was reinstalled, remove it and add it again.', p)
    case 'noAnswer': return t('Nothing answers at the address of «{name}». Check the host and the port.', p)
    case 'route': return t('Could not reach «{name}» through its proxy or tunnel.', p)
    case 'stillRefused': return t('The key was added, but «{name}» still does not accept it. Its SSH settings may read keys from another place.', p)
    case 'passwordLine': return t('Enter the password on one line.')
    case 'hostKeyUnconfirmed': return t('Confirm that this is your server first: nothing was sent to it.')
    case 'keyRefused': return t('«{name}» did not accept this key.', p)
    case 'keyHasPassphrase': return t('This key has a passphrase, so the app cannot use it for this login. Pick another key or use the password.')
    default: return t('Could not log in to «{name}» to add the app’s key.', p)
  }
}
