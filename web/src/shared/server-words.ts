/* Remote server command errors (`apps/desktop/src/server_views.rs`). */
import { t } from './i18n'

export type ServerErrorCode =
  | 'onServer'
  | 'serverCpuSpoofUnsupported'
  | 'serverNotFound'
  | 'serverUnusable'
  | 'serverInUse'
  | 'serverDirectHostLimit'
  | 'directHostUnsupported'
  | 'serverValue'
  | 'noServerPart'
  | 'serverPartFailed'

export function serverErrorWords(code: ServerErrorCode, p: Record<string, string>): string {
  switch (code) {
    case 'onServer': return t('This is not available on a server yet.')
    case 'serverCpuSpoofUnsupported': return t('«{name}» does not support CPU persona spoofing (requires arm64 Linux 6.15+).', p)
    case 'serverNotFound': return t('This server is not there any more.')
    case 'serverUnusable': return t('Machines cannot run on «{name}»: check the server first.', p)
    case 'serverInUse': return t('Profiles live on this server ({profiles}): delete them first.', p)
    case 'serverDirectHostLimit': return t('«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).', p)
    case 'directHostUnsupported': return t('{feature} is not available in Direct VPS mode.', p)
    case 'serverValue': return serverWords(p.why ?? '')
    case 'noServerPart': return t('This build of anclav has no server part for {arch} servers.', p)
    case 'serverPartFailed': return serverPartFailedWords(p.step ?? '', p)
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
    case 'route': return t('A server is reached directly or through an HTTP proxy, SOCKS5 proxy, or WireGuard tunnel.')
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
    default: return t('Could not install the server part on «{name}».', p)
  }
}
