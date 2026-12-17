/* A server that does not accept the app's key yet (`ServerKeyDialog`, ADR
   0019): whether its check asks how to add the key, and the server's pinned
   host key the person compares before anything is sent to it. */
import type { ServerView } from '~/shared/api'

/** The server's check says it does not take the app's key yet: the person
 *  may add it with one login (a password only when the server takes them). */
export function asksForKey(server: ServerView): boolean {
  return server.health.state === 'unreachable'
    && (server.health.refusal === 'keyRefused' || server.health.refusal === 'keysOnly')
}

/** The pinned host key as `{ kind, fingerprint }`; null before it is pinned. */
export function pinnedHostKey(server: ServerView): { kind: string; fingerprint: string } | null {
  const [kind, fingerprint] = (server.hostKey ?? '').split(' ')
  return kind && fingerprint?.startsWith('SHA256:') ? { kind, fingerprint } : null
}

/** The file on the server holding a host key of `kind`, for `ssh-keygen -lf`. */
export function hostKeyFile(kind: string): string {
  if (kind.startsWith('ecdsa')) return '/etc/ssh/ssh_host_ecdsa_key.pub'
  if (kind === 'ssh-rsa') return '/etc/ssh/ssh_host_rsa_key.pub'
  return '/etc/ssh/ssh_host_ed25519_key.pub'
}
