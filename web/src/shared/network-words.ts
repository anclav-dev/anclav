/* Why a connection did not go out, or why an exit does not work, in the
   person's words. The core sends the network's code (`anclav_net::Why::code`),
   never the system's text; a code this page does not know (a newer core, an
   older machine's `unknown`) has no words, and the row shows its verdict alone. */
import { t } from './i18n'

const WORDS: Record<string, () => string> = {
  noExit: () => t('This profile is offline'),
  tooManyConnections: () => t('Too many connections'),
  packetExit: () => t('Not through a tunnel'),
  outsideTunnel: () => t('Outside the tunnel’s addresses'),
  loopback: () => t('Loopback address'),
  privateNetwork: () => t('Local network'),
  linkLocal: () => t('Link-local address'),
  sharedAddressSpace: () => t('Provider’s internal network'),
  multicast: () => t('Broadcast address'),
  reserved: () => t('Reserved address'),
  unknownFakeAddress: () => t('An address the resolver never gave'),
  localName: () => t('Local network name'),
  badName: () => t('Malformed name'),
  numericName: () => t('An address posing as a name'),
  hostNetwork: () => t('This computer’s network'),
  onionRequiresTor: () => t('.onion addresses require a Tor exit'),
  blockedByList: () => t('Blocked by your list'),
  noAddress: () => t('The name has no address'),
  resolveFailed: () => t('The name was not found'),
  unreachable: () => t('Did not connect'),
  timedOut: () => t('No answer'),
  proxyUnreachable: () => t('The proxy cannot be reached'),
  proxyTimedOut: () => t('The proxy does not answer'),
  proxyAuthUnsupported: () => t('The proxy did not accept password authentication'),
  proxyLoginRefused: () => t('The proxy refused the login'),
  proxyWantsLogin: () => t('The proxy wants a login'),
  proxyFailed: () => t('The proxy refused the connection'),
  entryUnreachable: () => t('The entry hop cannot be reached'),
  entryTimedOut: () => t('The entry hop does not answer'),
  entryLoginRefused: () => t('The entry proxy refused the login'),
  entryTunnelDown: () => t('The entry WireGuard tunnel is down'),
  entrySshDown: () => t('The entry SSH tunnel is down'),
  incompatibleEntry: () => t('The entry hop cannot carry this exit'),
  tunnelSocket: () => t('The tunnel cannot open a socket'),
  endpointUnresolved: () => t('The tunnel’s server was not found'),
  endpointUnreachable: () => t('The tunnel’s server cannot be reached'),
  noAnswer: () => t('The tunnel’s server does not answer'),
  echoUnreadable: () => t('The address service gave no address'),
  echoUntrusted: () => t('The address service could not be verified'),
  exitPinPending: () => t('Verifying pinned exit'),
  exitAddressPending: () => t('Finding the exit’s address'),
  exitPinMismatch: () => t('Exit changed — network paused'),
  torBootstrapFailed: () => t('Cannot connect to the Tor network'),
  torBootstrapTimedOut: () => t('Connecting to the Tor network timed out'),
  torTransportMissing: () => t('A Tor bridge transport helper is not installed'),
}

/** The words for `code`; `preset`: the harness whose preset refused it. Empty
 *  for a code without words. */
export function whyWords(code: string, preset?: string): string {
  if (code === 'blockedByPreset') return preset ? t('Blocked by the {preset} preset', { preset }) : t('Blocked by a preset')
  return WORDS[code]?.() ?? ''
}

/** Why a running machine's exit does not connect, as one sentence; the verdict
 *  alone for a code without words. */
export function exitDownWords(why: string): string {
  const reason = whyWords(why)
  return reason ? t('The exit does not connect: {reason}', { reason }) : t('The exit does not connect.')
}
